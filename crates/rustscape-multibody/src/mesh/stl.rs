//! STL, as text and as bytes.

use super::{Soup, TRIANGLES, plain_text};
use crate::math::Vector;

/// Bytes before the triangles, and of each triangle.
const HEAD: usize = 84;
const EACH: usize = 50;

pub(super) fn read(bytes: &[u8]) -> Result<Soup, String> {
    // Some binary files begin with `solid` as well, so the size decides.
    let count = bytes.get(80..HEAD).and_then(|own| own.try_into().ok()).map(u32::from_le_bytes);
    let size = count.map(|count| HEAD as u64 + EACH as u64 * u64::from(count));
    if size == Some(bytes.len() as u64) {
        return binary(&bytes[HEAD..]);
    }
    let is_text = !bytes.iter().take(1000).any(|byte| *byte == 0);
    let plain = plain_text(bytes);
    let start = plain.trim_ascii_start().get(..5);
    if is_text && start.is_some_and(|own| own.eq_ignore_ascii_case(b"solid")) {
        return text(&plain);
    }
    match size {
        Some(size) if size > bytes.len() as u64 => Err(format!(
            "it ends early: {} triangles need {size} bytes, and it has {}",
            count.unwrap_or(0),
            bytes.len()
        )),
        // Some programs add bytes of their own at the end.
        Some(size) => {
            let end = usize::try_from(size).unwrap_or(bytes.len());
            binary(&bytes[HEAD..end])
        }
        None => Err("it is no STL file".into()),
    }
}

fn binary(bytes: &[u8]) -> Result<Soup, String> {
    let (triangles, _) = bytes.as_chunks::<EACH>();
    if triangles.len() > TRIANGLES {
        return Err(format!("it has more than {TRIANGLES} triangles"));
    }
    let mut own = Soup::default();
    own.corners.reserve_exact(3 * triangles.len());
    for triangle in triangles {
        // The normal in front follows from the corners.
        for corner in triangle[12..48].as_chunks::<12>().0 {
            let number = |k: usize| {
                let [a, b, c, d] = [0, 1, 2, 3].map(|n| corner[4 * k + n]);
                f64::from(f32::from_le_bytes([a, b, c, d]))
            };
            own.corners.push([number(0), number(1), number(2)]);
        }
    }
    own.triangles = (0..triangles.len()).map(|k| [3 * k, 3 * k + 1, 3 * k + 2]).collect();
    Ok(own)
}

fn text(bytes: &[u8]) -> Result<Soup, String> {
    let mut own = Soup::default();
    // Corners since the last facet began, or `None` outside of one.
    let mut open: Option<usize> = None;
    for (line, content) in bytes.split(|byte| *byte == b'\n').enumerate() {
        let wrong = |why: &str| format!("{why} in line {}", line + 1);
        let content = String::from_utf8_lossy(content);
        let mut words = content.split_whitespace();
        let Some(first) = words.next() else { continue };
        match first.to_ascii_lowercase().as_str() {
            "facet" if open.is_some() => return Err(wrong("a facet begins inside another one")),
            "facet" => open = Some(0),
            "vertex" => {
                let Some(count) = &mut open else {
                    return Err(wrong("there is a vertex outside of a facet"));
                };
                let numbers: Vec<f64> = words.map_while(|word| word.parse().ok()).collect();
                let corner: Vector =
                    numbers.try_into().map_err(|_| wrong("a vertex needs three numbers"))?;
                own.corners.push(corner);
                *count += 1;
            }
            "endfacet" => {
                if open.take() != Some(3) {
                    return Err(wrong("a facet does not have three vertices"));
                }
                let end = own.corners.len();
                own.triangles.push([end - 3, end - 2, end - 1]);
                if own.triangles.len() > TRIANGLES {
                    return Err(format!("it has more than {TRIANGLES} triangles"));
                }
            }
            "solid" | "outer" | "endloop" | "endsolid" => {}
            _ => return Err(wrong("there is something unknown")),
        }
    }
    if open.is_some() {
        return Err("it ends inside a facet".into());
    }
    Ok(own)
}
