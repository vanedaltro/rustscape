//! OBJ: corners and polygons as text.

use super::{Soup, TRIANGLES};

pub(super) fn read(bytes: &[u8]) -> Result<Soup, String> {
    let mut own = Soup::default();
    let mut line = 0;
    let mut rest = bytes;
    let mut polygon: Vec<usize> = Vec::new();
    while !rest.is_empty() {
        line += 1;
        let first = line;
        let (content, next) = take_line(rest, &mut line);
        rest = next;
        let wrong = |why: &str| format!("{why} in line {first}");
        let content = String::from_utf8_lossy(&content);
        let content = content.split('#').next().unwrap_or_default();
        let mut words = content.split_whitespace();
        match words.next() {
            Some("v") => {
                // A fourth number is a weight, and further ones are colours.
                let mut number = || words.next().and_then(|word| word.parse::<f64>().ok());
                let corner = [number(), number(), number()];
                let [Some(x), Some(y), Some(z)] = corner else {
                    return Err(wrong("a corner needs three numbers"));
                };
                own.corners.push([x, y, z]);
            }
            Some("f") => {
                polygon.clear();
                for word in words {
                    let index = word.split('/').next().and_then(|own| own.parse::<i64>().ok());
                    let count = i64::try_from(own.corners.len()).unwrap_or(i64::MAX);
                    // Negative numbers count from the last corner.
                    let place = match index {
                        Some(index) if index > 0 => index - 1,
                        Some(index) if index < 0 => index.checked_add(count).unwrap_or(-1),
                        _ => -1,
                    };
                    let place = usize::try_from(place).ok().filter(|k| *k < own.corners.len());
                    polygon.push(place.ok_or_else(|| wrong("a face has an unknown corner"))?);
                }
                if polygon.len() < 3 {
                    return Err(wrong("a face has less than three corners"));
                }
                if own.triangles.len() + polygon.len() > TRIANGLES + 2 {
                    return Err(format!("it has more than {TRIANGLES} triangles"));
                }
                let pairs = polygon[1..].windows(2);
                own.triangles.extend(pairs.map(|pair| [polygon[0], pair[0], pair[1]]));
            }
            // Normals, pictures, groups, lines and curves.
            _ => {}
        }
    }
    Ok(own)
}

/// One line and what follows. A `\` at the end joins the next line.
fn take_line<'a>(text: &'a [u8], line: &mut usize) -> (std::borrow::Cow<'a, [u8]>, &'a [u8]) {
    let cut = |text: &'a [u8]| match text.iter().position(|byte| *byte == b'\n') {
        Some(end) => (&text[..end], &text[end + 1..]),
        None => (text, &text[text.len()..]),
    };
    let (own, mut rest) = cut(text);
    let Some(own) = own.trim_ascii_end().strip_suffix(b"\\") else { return (own.into(), rest) };
    let mut all = own.to_vec();
    loop {
        *line += 1;
        let (next, after) = cut(rest);
        rest = after;
        all.push(b' ');
        let joined = next.trim_ascii_end().strip_suffix(b"\\").filter(|_| !rest.is_empty());
        all.extend(joined.unwrap_or(next));
        if joined.is_none() {
            return (all.into(), rest);
        }
    }
}
