//! The motion of a mechanism as outlines, read from the page that the engine
//! writes for it.

// Pictures need neither exact numbers nor large counts.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use serde_json::Value;

use super::drawing::{Outline, hull};

/// The numbers for a place: its position and its turn as a quaternion, whose
/// real part is the last.
const PLACE: usize = 7;

/// A picture as somebody far away sees it, with z upwards.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    right: [f64; 3],
    up: [f64; 3],
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [0, 1, 2].map(|n| {
        let (next, last) = ((n + 1) % 3, (n + 2) % 3);
        a[next] * b[last] - a[last] * b[next]
    })
}

fn unit(own: [f64; 3]) -> [f64; 3] {
    let length = dot(own, own).sqrt().max(1e-300);
    own.map(|part| part / length)
}

impl Look {
    /// The look from a direction. From above, y is upwards.
    pub fn from(place: [f64; 3]) -> Self {
        let place = unit(place);
        let above = if place[2].abs() > 0.999 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let right = unit(cross(above, place));
        Self { right, up: cross(place, right) }
    }

    pub fn seen(&self, point: [f64; 3]) -> (f64, f64) {
        (dot(point, self.right), dot(point, self.up))
    }
}

/// Bytes from text in base 64.
fn unpacked(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0_u32, 0);
    for letter in text.trim_end_matches('=').bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    Some(bytes)
}

fn singles(own: &Value) -> Option<Vec<f64>> {
    let bytes = unpacked(own.as_str()?)?;
    Some(bytes.as_chunks().0.iter().map(|own| f32::from_le_bytes(*own).into()).collect())
}

fn doubles(own: &Value) -> Option<Vec<f64>> {
    let bytes = unpacked(own.as_str()?)?;
    Some(bytes.as_chunks().0.iter().map(|own| f64::from_le_bytes(*own)).collect())
}

/// The bodies of a mechanism, and where they are.
pub struct Scene {
    times: Vec<f64>,
    places: Vec<f64>,
    /// The points of each body.
    bodies: Vec<Vec<[f64; 3]>>,
    /// The colour of each body. All pieces of a beam have one.
    colours: Vec<usize>,
}

impl Scene {
    pub fn read(page: &str) -> Result<Self, String> {
        let start = "<script type=\"application/json\" id=\"data\">";
        let data = page.split_once(start).and_then(|(_, own)| own.split_once("</script>"));
        let (data, _) = data.ok_or("the page with the motion has no data")?;
        let data: Value = serde_json::from_str(data).map_err(|own| own.to_string())?;
        Self::from(&data).ok_or_else(|| "the page with the motion has other data".to_owned())
    }

    fn from(data: &Value) -> Option<Self> {
        let (mut bodies, mut colours, mut names) = (Vec::new(), Vec::new(), Vec::new());
        for body in data["bodies"].as_array()? {
            let mut points = Vec::new();
            for facet in body["facets"].as_array()? {
                // The ground would hide everything.
                if facet["endless"].as_bool() == Some(false) {
                    let numbers = singles(&facet["points"])?;
                    points.extend(numbers.as_chunks::<3>().0);
                }
            }
            let name = body["name"].as_str()?;
            let whole = name.split_once("_plate").map_or(name, |(beam, _)| beam);
            // The ground is a body too, but nobody sees it.
            if names.last() != Some(&whole) {
                names.push(whole);
            }
            colours.push(names.len() - 1);
            bodies.push(points);
        }
        let (times, places) = (doubles(&data["times"])?, singles(&data["poses"])?);
        let whole = !times.is_empty() && places.len() == times.len() * bodies.len() * PLACE;
        whole.then_some(Self { times, places, bodies, colours })
    }

    fn placed(&self, moment: usize, body: usize, look: Look) -> Vec<(f64, f64)> {
        let start = (moment * self.bodies.len() + body) * PLACE;
        let numbers = &self.places[start..start + PLACE];
        let (place, axis, real) = (&numbers[..3], [numbers[3], numbers[4], numbers[5]], numbers[6]);
        let turned = |point: [f64; 3]| {
            let twice = cross(axis, point).map(|own| 2.0 * own);
            let more = cross(axis, twice);
            [0, 1, 2].map(|n| point[n] + real * twice[n] + more[n] + place[n])
        };
        hull(self.bodies[body].iter().map(|own| look.seen(turned(*own))).collect())
    }

    /// The outlines of all bodies at moments that are equally far apart, up to a
    /// time.
    pub fn outlines(
        &self,
        from: [f64; 3],
        count: usize,
        until: f64,
    ) -> Result<Vec<Vec<Outline>>, String> {
        let look = Look::from(from);
        let last = self.times[self.times.len() - 1];
        if count < 2 || until > last * (1.0 + 1e-9) {
            return Err(format!("a picture has at least two moments up to {last} s"));
        }
        let moment = |k: usize| {
            let time = until * k as f64 / (count - 1) as f64;
            self.times.partition_point(|own| *own < time - 1e-9).min(self.times.len() - 1)
        };
        let body = |k, own| Outline {
            points: self.placed(moment(k), own, look),
            colour: self.colours[own],
        };
        let bodies = |k| (0..self.bodies.len()).map(|own| body(k, own)).collect();
        Ok((0..count).map(bodies).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_in_base_64_are_read() {
        assert_eq!(unpacked("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(unpacked("+/A").unwrap(), [0xfb, 0xf0]);
        assert_eq!(unpacked("a b"), None);
    }

    #[test]
    fn a_look_has_z_upwards() {
        let front = Look::from([0.0, -1.0, 0.0]);
        assert_eq!(front.seen([1.0, 5.0, 2.0]), (1.0, 2.0));
        let above = Look::from([0.0, 0.0, 1.0]);
        assert_eq!(above.seen([1.0, 5.0, 2.0]), (1.0, 5.0));
    }

    #[test]
    fn bodies_are_turned_and_moved() {
        // A quarter of a turn about z takes x to y.
        let half = 0.5_f64.sqrt();
        let places = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 3.0, 0.0, 0.0, 0.0, 0.0, half, half];
        let bodies = vec![vec![[1.0, 0.0, 0.0]]];
        let scene = Scene { times: vec![0.0, 1.0], places, bodies, colours: vec![3] };
        let seen = scene.outlines([0.0, 0.0, 1.0], 2, 1.0).unwrap();
        assert_eq!(seen[0], [Outline { points: vec![(1.0, 0.0)], colour: 3 }]);
        let (x, y) = seen[1][0].points[0];
        assert!((x - 3.0).abs() < 1e-12 && (y - 1.0).abs() < 1e-12);
        assert!(scene.outlines([0.0, 0.0, 1.0], 2, 1.1).is_err());
        assert!(Scene::read("<html>").is_err());
    }
}
