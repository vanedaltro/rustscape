//! glTF 2.0, as text with data beside or inside it, and as one binary file.

use rustscape_ir::Diagnostic;
use serde_json::Value;

use super::files::LARGEST;
use super::{Soup, TRIANGLES, check_count, invalid};
use crate::math::{
    Matrix, Vector, add, cross, dot, from_quaternion, identity, is_turn, normalised, product, times,
};

/// The most values in the description. Large data are elsewhere.
const VALUES: usize = 4_000_000;

/// How many of them an object counts for. It takes more than 600 bytes.
const OBJECT: usize = 4;

/// The deepest tree of nodes.
const DEPTH: usize = 1000;

/// Numbers that glTF has for kinds of data and of primitives.
const FLOAT: u64 = 5126;
const BYTE: u64 = 5121;
const SHORT: u64 = 5123;
const WHOLE: u64 = 5125;
const STRIP: u64 = 5;
const FAN: u64 = 6;

/// Turns and stretches, and then moves.
#[derive(Clone, Copy)]
struct Place {
    turn: Matrix,
    shift: Vector,
}

struct File<'a> {
    name: &'a str,
    root: Value,
    buffers: Vec<Vec<u8>>,
}

pub(super) fn read(
    name: &str,
    bytes: &[u8],
    part: &dyn Fn(&str) -> Result<Vec<u8>, Diagnostic>,
) -> Result<Soup, Diagnostic> {
    let (text, inside) = if bytes.starts_with(b"glTF") {
        chunks(bytes).map_err(|why| invalid(name, why))?
    } else {
        (bytes, None)
    };
    // Every value takes much more memory than the two bytes of a short one, and
    // an object four times as much again.
    let weight = |byte: &u8| match byte {
        b'{' => OBJECT,
        b',' | b'[' => 1,
        _ => 0,
    };
    if text.iter().map(weight).sum::<usize>() > VALUES {
        return Err(invalid(name, "its description is too long"));
    }
    let root: Value = serde_json::from_slice(text)
        .map_err(|error| invalid(name, format!("its description is no valid JSON: {error}")))?;
    let mut file = File { name, root, buffers: Vec::new() };
    file.check()?;
    file.load(inside, part)?;
    let mut own = Soup::default();
    file.scene(&mut own)?;
    // Here, z points upwards.
    for corner in &mut own.corners {
        let [x, y, z] = *corner;
        *corner = [x, -z, y];
    }
    Ok(own)
}

/// The description and the data in a binary file.
fn chunks(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>), String> {
    let number = |at: usize| {
        let own = bytes.get(at..at + 4).and_then(|own| own.try_into().ok());
        own.map(u32::from_le_bytes).ok_or("it ends early")
    };
    if number(4)? != 2 {
        return Err(format!("it has version {} of glTF, not 2", number(4)?));
    }
    let chunk = |at: usize, kind: &[u8; 4]| {
        let size = usize::try_from(number(at)?).unwrap_or(usize::MAX);
        if bytes.get(at + 4..at + 8) != Some(kind) {
            return Err("a part of it is missing");
        }
        let end = (at + 8).checked_add(size).ok_or("it ends early")?;
        bytes.get(at + 8..end).map(|own| (own, end)).ok_or("it ends early")
    };
    let (text, end) = chunk(12, b"JSON")?;
    let data = if end < bytes.len() { Some(chunk(end, b"BIN\0")?.0) } else { None };
    Ok((text, data))
}

/// The whole number at a name, or another one if it is not there.
fn whole(value: &Value, name: &str, usual: usize) -> Option<usize> {
    match value.get(name) {
        None => Some(usual),
        Some(own) => own.as_u64().and_then(|own| usize::try_from(own).ok()),
    }
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value.get(name).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn numbers<const N: usize>(value: &Value, name: &str, usual: [f64; N]) -> Option<[f64; N]> {
    let Some(own) = value.get(name) else { return Some(usual) };
    let own: Option<Vec<f64>> = own.as_array()?.iter().map(Value::as_f64).collect();
    own?.try_into().ok()
}

impl File<'_> {
    fn wrong(&self, why: impl std::fmt::Display) -> Diagnostic {
        invalid(self.name, why)
    }

    fn check(&self) -> Result<(), Diagnostic> {
        let version = self.root.pointer("/asset/version").and_then(Value::as_str);
        if !version.is_some_and(|own| own.starts_with("2.")) {
            return Err(self.wrong("it is not a description in glTF 2"));
        }
        // How surfaces look does not matter here.
        let known = ["KHR_materials", "KHR_texture", "KHR_lights", "EXT_texture"];
        for own in list(&self.root, "extensionsRequired").iter().filter_map(Value::as_str) {
            if !known.iter().any(|start| own.starts_with(start)) {
                let help = "save it again without compression";
                return Err(self.wrong(format!("it needs `{own}`")).help(help));
            }
        }
        Ok(())
    }

    fn load(
        &mut self,
        inside: Option<&[u8]>,
        part: &dyn Fn(&str) -> Result<Vec<u8>, Diagnostic>,
    ) -> Result<(), Diagnostic> {
        let given = list(&self.root, "buffers");
        let (mut found, mut total) = (Vec::new(), 0);
        for (index, buffer) in given.iter().enumerate() {
            let size = whole(buffer, "byteLength", 0);
            let bytes = match buffer.get("uri").and_then(Value::as_str) {
                Some(uri) => match uri.strip_prefix("data:") {
                    Some(own) => own
                        .split_once(";base64,")
                        .and_then(|(_, text)| from_base64(text))
                        .ok_or_else(|| self.wrong("its data are not valid base64"))?,
                    None => part(&plain(uri))?,
                },
                None if index == 0 => inside.unwrap_or_default().to_vec(),
                None => return Err(self.wrong("a buffer has no data")),
            };
            if size.is_none_or(|size| size > bytes.len()) {
                return Err(self.wrong("a buffer is shorter than it says"));
            }
            // Each could be the same large file.
            total += bytes.len();
            if total as u64 > LARGEST || found.len() > 1000 {
                return Err(self.wrong("it has more than 100 MiB of data"));
            }
            found.push(bytes);
        }
        self.buffers = found;
        Ok(())
    }

    fn scene(&self, own: &mut Soup) -> Result<(), Diagnostic> {
        let nodes = list(&self.root, "nodes");
        let scenes = list(&self.root, "scenes");
        let which = whole(&self.root, "scene", 0);
        let scene = which.and_then(|which| scenes.get(which));
        let index = |value: &Value| {
            let own = value.as_u64().and_then(|own| usize::try_from(own).ok());
            own.filter(|own| *own < nodes.len()).ok_or_else(|| self.wrong("a node does not exist"))
        };
        let identity = Place { turn: identity(), shift: [0.0; 3] };
        let mut open = Vec::new();
        if let Some(scene) = scene {
            for node in list(scene, "nodes") {
                open.push((index(node)?, identity, 0));
            }
        } else {
            let mut is_child = vec![false; nodes.len()];
            for child in nodes.iter().flat_map(|node| list(node, "children")) {
                is_child[index(child)?] = true;
            }
            open.extend((0..nodes.len()).filter(|k| !is_child[*k]).map(|k| (k, identity, 0)));
        }
        // Every node has one parent, so none is met twice.
        let mut seen = vec![false; nodes.len()];
        while let Some((node, outer, depth)) = open.pop() {
            if std::mem::replace(&mut seen[node], true) || depth > DEPTH {
                return Err(self.wrong("its nodes are not a tree"));
            }
            let place = self.place(&nodes[node], &outer)?;
            for child in list(&nodes[node], "children") {
                open.push((index(child)?, place, depth + 1));
            }
            if nodes[node].get("mesh").is_some() {
                let mesh = whole(&nodes[node], "mesh", 0);
                let mesh = mesh.and_then(|mesh| list(&self.root, "meshes").get(mesh));
                let mesh = mesh.ok_or_else(|| self.wrong("a mesh does not exist"))?;
                for primitive in list(mesh, "primitives") {
                    self.primitive(primitive, &place, own)?;
                }
            }
        }
        Ok(())
    }

    /// Where a node is, seen from outside the scene.
    fn place(&self, node: &Value, outer: &Place) -> Result<Place, Diagnostic> {
        let wrong = || self.wrong("the place of a node is not valid");
        let own = if node.get("matrix").is_some() {
            // Column by column.
            let m: [f64; 16] = numbers(node, "matrix", [0.0; 16]).ok_or_else(wrong)?;
            let turn = [0, 1, 2].map(|i| [m[i], m[4 + i], m[8 + i]]);
            Place { turn, shift: [m[12], m[13], m[14]] }
        } else {
            let shift = numbers(node, "translation", [0.0; 3]).ok_or_else(wrong)?;
            let [x, y, z, w] = numbers(node, "rotation", [0.0, 0.0, 0.0, 1.0]).ok_or_else(wrong)?;
            let size = numbers(node, "scale", [1.0; 3]).ok_or_else(wrong)?;
            if !is_turn(&[w, x, y, z]) {
                return Err(wrong());
            }
            let turn: Matrix = from_quaternion(&normalised([w, x, y, z]));
            Place { turn: turn.map(|row| [0, 1, 2].map(|k| row[k] * size[k])), shift }
        };
        Ok(Place {
            turn: product(&outer.turn, &own.turn),
            shift: add(&times(&outer.turn, &own.shift), &outer.shift),
        })
    }

    fn primitive(&self, own: &Value, place: &Place, to: &mut Soup) -> Result<(), Diagnostic> {
        let mode = own.get("mode").map_or(Some(4), Value::as_u64);
        let mode = mode.ok_or_else(|| self.wrong("a primitive is not valid"))?;
        if mode < 4 {
            // Points and lines.
            return Ok(());
        }
        let Some(position) = own.pointer("/attributes/POSITION") else { return Ok(()) };
        let first = to.corners.len();
        for row in self.rows::<12>(position, "VEC3", &[FLOAT])? {
            let number = |k: usize| f32::from_le_bytes([0, 1, 2, 3].map(|n| row[4 * k + n]));
            let own = [number(0), number(1), number(2)].map(f64::from);
            to.corners.push(add(&times(&place.turn, &own), &place.shift));
        }
        let count = to.corners.len() - first;
        check_count(self.name, to.corners.len() / 3)?;
        let order: Vec<usize> = match own.get("indices") {
            Some(indices) => self.indices(indices)?,
            None => (0..count).collect(),
        };
        if order.iter().any(|k| *k >= count) {
            return Err(self.wrong("a triangle has a corner that does not exist"));
        }
        let mut triangles: Vec<[usize; 3]> = match mode {
            STRIP => {
                let turned = |(k, own): (usize, &[usize])| {
                    if k % 2 == 0 { [own[0], own[1], own[2]] } else { [own[1], own[0], own[2]] }
                };
                order.windows(3).enumerate().map(turned).collect()
            }
            FAN => order
                .get(1..)
                .unwrap_or_default()
                .windows(2)
                .map(|w| [order[0], w[0], w[1]])
                .collect(),
            _ => order.as_chunks().0.to_vec(),
        };
        // A place that mirrors turns the triangles over.
        let [a, b, c] = &place.turn;
        let mirrors = dot(a, &cross(b, c)) < 0.0;
        for triangle in &mut triangles {
            *triangle = triangle.map(|k| k + first);
            if mirrors {
                triangle.swap(1, 2);
            }
        }
        check_count(self.name, to.triangles.len() + triangles.len())?;
        to.triangles.extend(triangles);
        Ok(())
    }

    fn indices(&self, accessor: &Value) -> Result<Vec<usize>, Diagnostic> {
        let kind = self.accessor(accessor)?.get("componentType").and_then(Value::as_u64);
        let big = |own: u32| usize::try_from(own).unwrap_or(usize::MAX);
        Ok(match kind {
            Some(BYTE) => {
                self.rows::<1>(accessor, "SCALAR", &[BYTE])?.map(|[own]| usize::from(own)).collect()
            }
            Some(SHORT) => self
                .rows::<2>(accessor, "SCALAR", &[SHORT])?
                .map(|own| usize::from(u16::from_le_bytes(own)))
                .collect(),
            _ => self
                .rows::<4>(accessor, "SCALAR", &[WHOLE])?
                .map(|own| big(u32::from_le_bytes(own)))
                .collect(),
        })
    }

    fn accessor(&self, index: &Value) -> Result<&Value, Diagnostic> {
        let own = index.as_u64().and_then(|own| usize::try_from(own).ok());
        let own = own.and_then(|own| list(&self.root, "accessors").get(own));
        own.ok_or_else(|| self.wrong("data that it uses do not exist"))
    }

    /// The rows of an accessor with this many bytes each. That they exist is
    /// known before anything is taken from them.
    fn rows<const N: usize>(
        &self,
        index: &Value,
        shape: &str,
        kinds: &[u64],
    ) -> Result<impl Iterator<Item = [u8; N]>, Diagnostic> {
        let own = self.accessor(index)?;
        let fits = own.get("type").and_then(Value::as_str) == Some(shape)
            && own.get("componentType").and_then(Value::as_u64).is_some_and(|k| kinds.contains(&k));
        if !fits {
            return Err(self.wrong("corners or triangles have an unusual kind of numbers"));
        }
        if own.get("sparse").is_some() || own.get("bufferView").is_none() {
            let help = "save it again without sparse accessors";
            return Err(self.wrong("it has data that are only changes of others").help(help));
        }
        let missing = || self.wrong("data that it uses are beyond the end of a buffer");
        let view = whole(own, "bufferView", 0);
        let view = view.and_then(|view| list(&self.root, "bufferViews").get(view));
        let view = view.ok_or_else(missing)?;
        let get = |value: &Value, name: &str, usual| whole(value, name, usual).ok_or_else(missing);
        let buffer = self.buffers.get(get(view, "buffer", 0)?).ok_or_else(missing)?;
        let start = get(view, "byteOffset", 0)?;
        let end = start.checked_add(get(view, "byteLength", 0)?);
        let bytes = end.and_then(|end| buffer.get(start..end)).ok_or_else(missing)?;
        let (offset, count) = (get(own, "byteOffset", 0)?, get(own, "count", 0)?);
        let stride = get(view, "byteStride", N)?.max(N);
        // The last row may end before the stride does.
        let last = count.saturating_sub(1).checked_mul(stride).and_then(|own| own.checked_add(N));
        let size = last.and_then(|last| last.checked_add(offset));
        if count > 0 && size.is_none_or(|size| size > bytes.len()) {
            return Err(missing());
        }
        if count > 3 * TRIANGLES {
            return Err(self.wrong(format!("it has more than {TRIANGLES} triangles")));
        }
        let row = move |k: usize| std::array::from_fn(|n| bytes[offset + k * stride + n]);
        Ok((0..count).map(row))
    }
}

/// A path without the escapes that addresses have.
fn plain(uri: &str) -> String {
    let bytes = uri.as_bytes();
    let (mut found, mut k) = (Vec::with_capacity(bytes.len()), 0);
    while k < bytes.len() {
        let digits = bytes.get(k + 1..k + 3).and_then(|own| str::from_utf8(own).ok());
        let code = digits.and_then(|own| u8::from_str_radix(own, 16).ok());
        match code {
            Some(code) if bytes[k] == b'%' => {
                found.push(code);
                k += 3;
            }
            _ => {
                found.push(bytes[k]);
                k += 1;
            }
        }
    }
    String::from_utf8_lossy(&found).into_owned()
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    let mut found = Vec::with_capacity(text.len() / 4 * 3 + 2);
    for group in text.chunks(4) {
        let mut bits = 0_u32;
        for own in group {
            let value = match own {
                b'A'..=b'Z' => own - b'A',
                b'a'..=b'z' => own - b'a' + 26,
                b'0'..=b'9' => own - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            bits = bits << 6 | u32::from(value);
        }
        if group.len() == 1 {
            return None;
        }
        bits <<= 6 * (4 - group.len());
        found.extend(&bits.to_be_bytes()[1..group.len()]);
    }
    Some(found)
}
