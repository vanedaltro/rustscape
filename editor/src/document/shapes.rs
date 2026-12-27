//! CAD files that belong to a model.
//!
//! The texts of a model name them, and the engine takes shapes and masses from
//! them. They are never changed here, so copies of a list share their bytes.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// The most bytes of all CAD files of a model. A browser gives an engine little
/// memory, and reading a STEP file takes several times its size.
pub const LARGEST: usize = 32 << 20;

/// Files with parts that a text can name, with what belongs to a file of glTF.
const ENDS: [&str; 7] = ["step", "stp", "stl", "obj", "gltf", "glb", "bin"];

/// The content of a CAD file.
#[derive(Clone)]
pub struct Shape {
    bytes: Arc<[u8]>,
    /// The same for the same content. The storage of a browser finds it so.
    id: Arc<str>,
}

impl Shape {
    pub fn new(bytes: Vec<u8>) -> Self {
        // Two sums of the kind FNV-1a with different beginnings. Nobody has to be
        // kept from making two files with the same one: they would be their own.
        let mut sums = [0xcbf2_9ce4_8422_2325_u64, 0x9ae1_6a3b_2f90_404f];
        for byte in &bytes {
            for sum in &mut sums {
                *sum = (*sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
            }
            sums[1] = sums[1].rotate_left(7);
        }
        let id = format!("{:x}-{:016x}{:016x}", bytes.len(), sums[0], sums[1]);
        Self { bytes: bytes.into(), id: id.into() }
    }

    pub fn bytes(&self) -> &Arc<[u8]> {
        &self.bytes
    }

    #[cfg_attr(not(any(test, target_family = "wasm")), expect(dead_code, reason = "for browsers"))]
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl PartialEq for Shape {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Shape {}

impl std::fmt::Debug for Shape {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(out, "{} bytes", self.bytes.len())
    }
}

/// CAD files by the paths with which the texts of a model name them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shapes(BTreeMap<String, Shape>);

impl Shapes {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, path: &str) -> Option<&Shape> {
        self.0.get(path)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Shape)> {
        self.0.iter().map(|(path, own)| (&**path, own))
    }

    pub fn insert(&mut self, path: String, own: Shape) {
        self.0.insert(path, own);
    }

    pub fn remove(&mut self, path: &str) {
        self.0.remove(path);
    }

    /// A path that these files and others have for different contents. Whoever puts
    /// both together would change what the model had, and nobody would see it.
    pub fn differs(&self, others: &Self) -> Option<&str> {
        let is_other = |own: &(&str, &Shape)| others.get(own.0).is_some_and(|new| new != own.1);
        self.iter().find(is_other).map(|own| own.0)
    }

    /// These files and others, which come in place of those with the same paths.
    pub fn with(&self, others: &Self) -> Self {
        let mut all = self.clone();
        all.0.extend(others.0.iter().map(|(path, own)| (path.clone(), own.clone())));
        all
    }

    /// The bytes of all files together.
    pub fn size(&self) -> usize {
        self.0.values().map(|own| own.bytes.len()).sum()
    }

    /// The files that somebody can look at: all but the data beside others.
    pub fn parts(&self) -> impl Iterator<Item = &str> {
        self.iter().map(|own| own.0).filter(|own| end(own) != "bin")
    }

    /// The names of all files in words.
    pub fn names(&self) -> String {
        self.iter().map(|own| own.0).collect::<Vec<_>>().join(", ")
    }

    /// What has to be told to somebody who has these files, so that they have
    /// those: paths with the new files, or without one if it is no longer there.
    pub fn changes(&self, new: &Self) -> Vec<(String, Option<Arc<[u8]>>)> {
        let gone = self.iter().filter(|own| new.get(own.0).is_none());
        let gone = gone.map(|own| (own.0.to_owned(), None));
        let other = new.iter().filter(|own| self.get(own.0) != Some(own.1));
        gone.chain(other.map(|(path, own)| (path.to_owned(), Some(own.bytes.clone())))).collect()
    }
}

/// The end of a name in small letters, without its dot.
pub fn end(name: &str) -> String {
    let end = Path::new(name).extension().and_then(|own| own.to_str());
    end.unwrap_or_default().to_ascii_lowercase()
}

/// Whether a file with this name is a CAD file, or belongs to one.
pub fn is_shape(name: &str) -> bool {
    ENDS.contains(&&*end(name))
}

/// A path that a text can have between its quotes. A `#` would begin the name
/// of a part, and a browser on Windows can have other signs between folders.
pub fn plain(path: &str) -> String {
    let is_odd = |own: char| own.is_control() || "#\\':*?\"<>|".contains(own);
    path.chars().map(|own| if is_odd(own) { '_' } else { own }).collect()
}

/// The CAD files that a text names, in the order of the text.
pub fn named(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in crate::scape::without_comments(text).lines() {
        for own in line.split('\'').skip(1).step_by(2) {
            let path = own.split('#').next().unwrap_or(own);
            if is_shape(path) && !found.iter().any(|own| own == path) {
                found.push(path.to_owned());
            }
        }
    }
    found
}

/// The unit of all densities in a text, if they are the same: what somebody has
/// written for the parts, such as `2700 kg/m^3`.
pub fn density(text: &str) -> Option<String> {
    let mut all = text.split("density").skip(1).filter_map(|own| {
        let own = own.trim_start().strip_prefix('=')?.trim_start().strip_prefix('{')?;
        let (value, unit) = own.split_once('}')?.0.split_once(',')?;
        Some(format!("{} {}", value.trim(), unit.trim().trim_matches('\'')))
    });
    let first = all.next()?;
    all.all(|own| own == first).then_some(first)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(all: &[(&str, &str)]) -> Shapes {
        let mut own = Shapes::default();
        for (path, bytes) in all {
            own.insert((*path).to_owned(), Shape::new(bytes.as_bytes().to_vec()));
        }
        own
    }

    #[test]
    fn only_what_is_new_is_told() {
        let (old, new) = (some(&[("a.step", "1"), ("b.stl", "2")]), some(&[("a.step", "3")]));
        let told: Vec<_> = old.changes(&new).into_iter().map(|own| (own.0, own.1)).collect();
        assert_eq!(told, [("b.stl".into(), None), ("a.step".into(), Some(b"3".as_slice().into()))]);
        assert_eq!(new.changes(&some(&[("a.step", "3")])), []);
        assert_eq!(old.with(&new), some(&[("a.step", "3"), ("b.stl", "2")]));
        assert_eq!(old.differs(&new), Some("a.step"));
        assert_eq!(new.with(&old).differs(&old), None);
        assert_eq!((old.size(), &*old.names()), (2, "a.step, b.stl"));
        assert_ne!(Shape::new(vec![1, 2]).id(), Shape::new(vec![2, 1]).id());
    }

    #[test]
    fn a_text_says_which_files_it_needs() {
        let text = "mechanism a\n  bodies\n    b = mesh('cad/A 1.STEP#b#2', density = {2700, 'kg/m^3'}); \
                    % mesh('c.stl')\n    d = mesh('cad/A 1.STEP#d', density = {2700, 'kg/m^3'});\n\
                    e = mesh('e.glb', mass = {1, 'kg'});\n  end\nend\n";
        assert_eq!(named(text), ["cad/A 1.STEP", "e.glb"]);
        assert_eq!(density(text).as_deref(), Some("2700 kg/m^3"));
        assert_eq!(density(&text.replacen("2700", "7850", 1)), None);
        assert_eq!(plain("a#1's.step"), "a_1_s.step");
        assert!(is_shape("x.Stp") && !is_shape("x.scape") && !is_shape("step"));
    }
}
