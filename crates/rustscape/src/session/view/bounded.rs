//! Pages with the motion of a mechanism that are not larger than somebody allows.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::{
    MOMENTS, PAGE, PLACES, Simulation, ViewOptions, distinct, doubles, length, numbers, page,
    singles, water, wrong,
};
use crate::session::Outcome;
use crate::{Facets, Figure};

/// How many moments a motion keeps if boxes in place of shapes make room for them.
const FEWEST_MOMENTS: usize = 200;
/// The bytes of a list of numbers in base 64.
const fn packed_size(bytes: usize) -> usize {
    bytes.div_ceil(3) * 4
}

/// A page of [`Simulation::view_within`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BoundedView {
    /// The page in HTML.
    pub page: String,
    /// What was left out or made simpler, in a sentence for each. Names of bodies
    /// in them are texts of the model.
    pub left_out: Vec<String>,
}

/// The bytes of a facet in a page.
fn size(own: &Facets) -> usize {
    let list = |length: usize| packed_size(12 * length);
    list(own.points.len()) + list(own.normals.len()) + list(own.triangles.len()) + 160
}

/// The box around a facet.
pub(super) fn boxed(own: &Facets) -> Facets {
    let mut ends = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
    for point in &own.points {
        for k in 0..3 {
            ends[0][k] = ends[0][k].min(point[k]);
            ends[1][k] = ends[1][k].max(point[k]);
        }
    }
    let mut result = Facets { color: own.color, ..Facets::default() };
    for axis in 0..3 {
        let (next, last) = ((axis + 1) % 3, (axis + 2) % 3);
        for side in 0..2 {
            let start = result.points.len();
            for (a, b) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let mut point = [0.0; 3];
                (point[axis], point[next], point[last]) =
                    (ends[side][axis], ends[a][next], ends[b][last]);
                result.points.push(point);
                let mut normal = [0.0; 3];
                normal[axis] = if side == 0 { -1.0 } else { 1.0 };
                result.normals.push(normal);
            }
            // Anticlockwise as seen from outside.
            let (second, third) = if side == 0 { (2, 1) } else { (1, 2) };
            result.triangles.push([start, start + second, start + third]);
            let (second, third) = if side == 0 { (3, 2) } else { (2, 3) };
            result.triangles.push([start, start + second, start + third]);
        }
    }
    result
}

/// The facets, counted through all of them, for which a box must be enough so that
/// all need at most `room` bytes. The largest come first. `shapes` is what all
/// need, before and after.
fn simpler(facets: &[(&str, &Facets)], shapes: &mut usize, room: usize) -> BTreeSet<usize> {
    let mut heavy: Vec<usize> = (0..facets.len()).filter(|k| !facets[*k].1.endless).collect();
    heavy.sort_by_key(|k| size(facets[*k].1));
    let (mut boxes, small) = (BTreeSet::new(), size(&boxed(&Facets::default())));
    while *shapes > room
        && let Some(next) = heavy.pop()
        && size(facets[next].1) > small
    {
        *shapes = *shapes - size(facets[next].1) + small;
        boxes.insert(next);
    }
    boxes
}

/// Says for which shapes boxes stand.
fn replaced(facets: &[(&str, &Facets)], boxes: &BTreeSet<usize>) -> Option<String> {
    let mut names: Vec<String> = boxes.iter().map(|k| facets[*k].0.to_owned()).collect();
    names.dedup();
    (!names.is_empty()).then(|| format!("Boxes stand for the shapes of {}.", listed(&names)))
}

/// Names for people: the first ones, and how many others there are.
fn listed(names: &[String]) -> String {
    const SHOWN: usize = 5;
    let short = |name: &String| {
        let start: String = name.chars().take(60).collect();
        if start.len() < name.len() { format!("{start}…") } else { start }
    };
    let first = names.iter().take(SHOWN).map(short).collect::<Vec<_>>().join(", ");
    match names.len().saturating_sub(SHOWN) {
        0 => first,
        more => format!("{first} and {more} more"),
    }
}

impl Simulation {
    /// All bodies with their names.
    fn figures(&self) -> Vec<(String, Figure)> {
        let scenes = self.model().inner().model().scenes.iter();
        let all = scenes.flat_map(|scene| {
            let name = |own: &Figure| super::super::live::body(&scene.path, &own.name);
            scene.scenery.figures(1.0).into_iter().map(move |own| (name(&own), own))
        });
        all.collect()
    }

    /// A page of at most so many bytes that only draws the mechanisms, where they
    /// are now. It is for a program that shows it in a frame, such as a notebook,
    /// and tells it with messages where the bodies are while the run goes on.
    /// Shapes with many triangles become boxes if there is no room for them.
    ///
    /// The page sends the message `ready` to the page around it. Then it accepts
    /// objects from there: `places` is an `ArrayBuffer` with the numbers of
    /// [`Picture::to_json`](crate::session::Picture::to_json), `time` is the time in
    /// seconds, which the waves of a sea need, and `dark` says whether it is on a dark
    /// page. Mooring lines are not drawn.
    ///
    /// # Errors
    ///
    /// Fails if the model has no mechanism, the run cannot start, or not even
    /// boxes are small enough.
    pub fn stage_within(&mut self, bytes: usize) -> Outcome<BoundedView> {
        let places = self.places_now()?;
        let reach = places.iter().map(|own| length(&own.position)).fold(0.0, f64::max);
        let figures = self.figures();
        let facets: Vec<(&str, &Facets)> = figures
            .iter()
            .flat_map(|(name, own)| own.facets.iter().map(move |facet| (&**name, facet)))
            .collect();
        let mut shapes: usize = facets.iter().map(|(_, own)| size(own)).sum();
        let mut fixed = PAGE.len() + 500 + figures.len() * 200;
        loop {
            let boxes = simpler(&facets, &mut shapes, bytes.saturating_sub(fixed));
            let mut data = json!({
                "stage": true,
                "times": doubles(&[self.time()]),
                "poses": singles(numbers(&places)),
                "bodies": self.bodies(2.0 * reach, &boxes),
                "plots": []
            });
            // The messages have no places of lines.
            water::add(&mut data, &self.model().inner().model().scenes, &[]);
            let page = page(self.model().name(), "", &data);
            if page.len() <= bytes {
                let left_out = replaced(&facets, &boxes).into_iter().collect();
                return Ok(BoundedView { page, left_out });
            }
            if fixed + shapes > bytes {
                let text = format!("the bodies need {} bytes, and {bytes} are allowed", page.len());
                return Err(wrong("too-large", text).into());
            }
            // Signs of names can need more room than was expected.
            fixed += page.len() - bytes;
            shapes = facets.iter().map(|(_, own)| size(own)).sum();
        }
    }

    /// Like [`view`](Self::view), with a page of at most so many bytes, for places
    /// that keep it, such as notebooks.
    ///
    /// Shapes with many triangles become boxes if there is no room for at least 200
    /// moments otherwise, the largest shapes first. Then as many moments stay as
    /// fit, spread over the time.
    ///
    /// # Errors
    ///
    /// Fails like [`view`](Self::view), or if not even a page with boxes and two
    /// moments is small enough.
    pub fn view_within(&self, options: &ViewOptions, bytes: usize) -> Outcome<BoundedView> {
        self.check_view(options)?;
        let title = options.title.as_deref().unwrap_or(&self.model().inner().model().name);
        let figures = self.figures();
        let count = figures.len().max(1);
        let recorded = distinct(&self.results.times()?).count();
        let wanted = recorded.min(MOMENTS).min(PLACES / count).max(2);
        // Curves get a quarter; they keep their peaks with any number of points.
        let curves = self.chosen(&options.plots)?.len();
        let points = (bytes / 4 / 22 / curves.max(1)).clamp(50, MOMENTS);
        let plots = Value::Array(self.plots(&options.plots, points)?);

        let strands = self.strands_recorded();
        let bends = water::needed(&strands).count();
        let frame = packed_size(28 * count) + packed_size(4 * bends) + 12;
        let names: usize = figures.iter().map(|(name, _)| 2 * name.len() + 80).sum();
        let fixed = PAGE.len() + 4 * title.len() + plots.to_string().len() + names + 200;
        let mut extra = json!({});
        water::add(&mut extra, &self.model().inner().model().scenes, &strands);
        let fixed = fixed + extra.to_string().len();
        let facets: Vec<(&str, &Facets)> = figures
            .iter()
            .flat_map(|(name, own)| own.facets.iter().map(move |facet| (&**name, facet)))
            .collect();
        let mut shapes: usize = facets.iter().map(|(_, own)| size(own)).sum();
        let room = bytes.saturating_sub(fixed + wanted.min(FEWEST_MOMENTS) * frame);
        let boxes = simpler(&facets, &mut shapes, room);

        let mut most = (bytes.saturating_sub(fixed + shapes) / frame).min(wanted);
        let mut least = fixed + shapes + 2 * frame;
        while most >= 2 {
            let (mut data, shown) = self.scene(most, &boxes)?;
            data["plots"] = plots.clone();
            let page = page(title, "", &data);
            if page.len() > bytes {
                // Signs of names can need more room than was expected.
                least = least.max(page.len() - (shown.saturating_sub(2)) * frame);
                most = most.saturating_sub((page.len() - bytes) / frame + 1);
                continue;
            }
            let mut left_out = Vec::new();
            if shown < recorded {
                left_out.push(format!("{shown} of {recorded} recorded moments are shown."));
            }
            left_out.extend(replaced(&facets, &boxes));
            let rows = self.results().len();
            if curves > 0 && points < rows.min(MOMENTS) {
                let text = "values are plotted, among them the smallest and the largest.";
                left_out.push(format!("At most {points} of {rows} {text}"));
            }
            return Ok(BoundedView { page, left_out });
        }
        let text = format!("the motion needs {least} bytes, and {bytes} are allowed");
        Err(wrong("too-large", text).help("allow more, or plot fewer variables").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_closed_and_shows_its_outside() {
        let points = vec![[1.0, 2.0, 3.0], [-1.0, 5.0, 3.5], [0.0, 3.0, 9.0]];
        let own = boxed(&Facets { points, color: [0.5; 4], ..Facets::default() });
        assert_eq!((own.points.len(), own.triangles.len()), (24, 12));
        let mut volume = 0.0;
        for corners in &own.triangles {
            let point = |place: usize| own.points[corners[place]];
            let edge = |place: usize| [0, 1, 2].map(|k| point(place)[k] - point(0)[k]);
            let (first, second) = (edge(1), edge(2));
            let turned = |k: usize| ((k + 1) % 3, (k + 2) % 3);
            let across = [0, 1, 2].map(|k| {
                let (next, last) = turned(k);
                first[next] * second[last] - first[last] * second[next]
            });
            let dot = |one: [f64; 3]| (0..3).map(|k| one[k] * across[k]).sum::<f64>();
            assert!(dot(own.normals[corners[0]]) > 0.0);
            volume += dot(point(0)) / 6.0;
        }
        assert!((volume - 2.0 * 3.0 * 6.0).abs() < 1e-12, "{volume}");
    }

    #[test]
    fn long_lists_of_names_are_cut() {
        let names: Vec<String> = (0..7).map(|k| format!("b{k}")).collect();
        assert_eq!(listed(&names), "b0, b1, b2, b3, b4 and 2 more");
        assert_eq!(listed(&["é".repeat(61)]), format!("{}…", "é".repeat(60)));
    }
}
