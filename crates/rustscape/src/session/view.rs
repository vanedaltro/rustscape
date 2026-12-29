//! A page that shows how a mechanism moves.

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Value, json};

use super::{Channel, Outcome, Simulation};
use crate::results::Selection;
use crate::{Diagnostic, Facets, Figure, Pose, Strand};

mod bounded;
pub(super) mod water;

pub use bounded::BoundedView;

/// The page, with places for its title and data.
const PAGE: &str = include_str!("view/page.html");
/// The most moments, places of bodies, triangles and plots of a page.
const MOMENTS: usize = 3000;
const PLACES: usize = 600_000;
const TRIANGLES: usize = 1_000_000;
const PLOTS: usize = 40;

/// What a page of [`Simulation::view`] shows in addition to the motion.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ViewOptions {
    /// Patterns of recorded variables that are plotted, as in `robot.*.q`. See
    /// [`Selection`].
    pub plots: Vec<String>,
    /// The title, or the name of the model if there is none.
    pub title: Option<String>,
}

impl ViewOptions {
    /// Plots of the variables that match these patterns.
    #[must_use]
    pub fn plotting(patterns: &[&str]) -> Self {
        Self { plots: patterns.iter().map(ToString::to_string).collect(), title: None }
    }
}

fn wrong(code: &'static str, text: impl Into<String>) -> Diagnostic {
    Diagnostic::error(code, text)
}

/// Bytes as text in base 64.
fn packed(bytes: impl IntoIterator<Item = u8>) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = bytes.into_iter();
    let mut text = String::new();
    while let Some(first) = bytes.next() {
        let others = [bytes.next(), bytes.next()];
        let all = [0, first, others[0].unwrap_or(0), others[1].unwrap_or(0)];
        let all = u32::from_be_bytes(all);
        let present = 2 + others.iter().flatten().count();
        for k in 0..4 {
            let letter = LETTERS[(all >> (18 - 6 * k) & 63) as usize];
            text.push(if k < present { char::from(letter) } else { '=' });
        }
    }
    text
}

pub(super) fn doubles(list: &[f64]) -> String {
    packed(list.iter().flat_map(|x| x.to_le_bytes()))
}

/// Pictures need half the digits.
#[allow(clippy::cast_possible_truncation)]
pub(super) fn singles(list: impl IntoIterator<Item = f64>) -> String {
    packed(list.into_iter().flat_map(|x| (x as f32).to_le_bytes()))
}

fn escaped(text: &str) -> String {
    let mut own = String::new();
    for letter in text.chars() {
        match letter {
            '&' => own.push_str("&amp;"),
            '<' => own.push_str("&lt;"),
            '>' => own.push_str("&gt;"),
            '"' => own.push_str("&quot;"),
            '\'' => own.push_str("&#39;"),
            _ => own.push(letter),
        }
    }
    own
}

/// The last row of each time.
fn distinct(times: &[f64]) -> impl Iterator<Item = usize> + '_ {
    (0..times.len()).filter(|row| times.get(row + 1).is_none_or(|next| *next > times[*row]))
}

/// Rows at increasing times, at most `most`, that are spread over the whole
/// time. Of several rows with the same time, the last counts.
fn moments(times: &[f64], most: usize) -> Vec<usize> {
    let (Some(first), Some(last)) = (times.first(), times.last()) else { return Vec::new() };
    let rows: Vec<usize> = distinct(times).collect();
    if rows.len() <= most {
        return rows;
    }
    // Slots of equal length; each keeps its last row.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    let slot = |row: usize| ((times[row] - first) / (last - first) * (most - 2) as f64) as usize;
    let kept = rows
        .iter()
        .enumerate()
        .filter(|(k, row)| *k == 0 || rows.get(k + 1).is_none_or(|next| slot(*next) > slot(**row)));
    kept.map(|(_, row)| *row).collect()
}

/// Rows of a plot. If there are more than a screen can show, only the smallest
/// and the largest value of each group remain.
fn outline(values: &[f64], most: usize) -> Vec<usize> {
    if values.len() <= most {
        return (0..values.len()).collect();
    }
    let mut rows = vec![0];
    let group = values.len().div_ceil(most / 2 - 1);
    for start in (0..values.len()).step_by(group) {
        let own = start..(start + group).min(values.len());
        let by = |a: &usize, b: &usize| values[*a].total_cmp(&values[*b]);
        let (low, high) = (own.clone().min_by(by), own.max_by(by));
        rows.extend(low.min(high));
        rows.extend(low.max(high));
    }
    rows.push(values.len() - 1);
    rows.dedup();
    rows
}

pub(super) fn facet(own: &Facets) -> Value {
    let whole = |k: &usize| u32::try_from(*k).unwrap_or(0).to_le_bytes();
    json!({
        "points": singles(own.points.iter().flatten().copied()),
        "normals": singles(own.normals.iter().flatten().copied()),
        "triangles": packed(own.triangles.iter().flatten().flat_map(whole)),
        "color": own.color,
        "endless": own.endless
    })
}

pub(super) fn length(own: &[f64; 3]) -> f64 {
    own.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// How far something with an end reaches from the origin of its body.
pub(super) fn radius(figure: &Figure) -> f64 {
    let ends = figure.facets.iter().filter(|own| !own.endless);
    ends.flat_map(|own| &own.points).map(length).fold(0.0, f64::max)
}

/// The numbers of places as pages have them.
pub(super) fn numbers<'p>(places: impl IntoIterator<Item = &'p Pose>) -> impl Iterator<Item = f64> {
    places
        .into_iter()
        .flat_map(|Pose { position: [x, y, z], turn: [w, i, j, k] }| [*x, *y, *z, *i, *j, *k, *w])
}

/// Fills the page.
fn page(title: &str, policy: &str, data: &Value) -> String {
    // Nothing in a text can end the element with the data.
    let data = data.to_string().replace('<', "\\u003c");
    let title = escaped(title);
    let mut page = String::with_capacity(PAGE.len() + data.len() + 2 * title.len());
    let mut rest = PAGE;
    while let Some((before, after)) = rest.split_once("{{") {
        let (name, after) = after.split_once("}}").unwrap_or((after, ""));
        page.push_str(before);
        page.push_str(match name {
            "title" => &title,
            "policy" => policy,
            _ => &data,
        });
        rest = after;
    }
    page.push_str(rest);
    page
}

impl Simulation {
    /// A page in HTML that shows the mechanisms of the model in motion, with
    /// plots beside it. Everything is inside: it works without a network and
    /// from a file, in any browser with WebGL 2.
    ///
    /// It needs the positions of all joints among the recorded variables, as
    /// they are by default. Long runs keep about 3000 moments, spread over the
    /// time, and plots their smallest and largest values. Bodies look as in
    /// [`Recording`](crate::multibody::Recording).
    ///
    /// ```
    /// use rustscape::session::{CompileOptions, Options, Project, ViewOptions};
    ///
    /// let text = "mechanism pendulum
    ///   bodies
    ///     bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
    ///   end
    ///   joints
    ///     hinge = revolute(ground, bob, [0 -1 0]);
    ///   end
    /// end";
    /// let model = Project::from_text("pendulum.scape", text).model(None, &[])?;
    /// let mut run = model.compile(&CompileOptions::default())?.simulate(&Options::until(1.0))?;
    /// run.run()?;
    /// let page = run.view(&ViewOptions::plotting(&["hinge.q"]))?;
    /// assert!(page.starts_with("<!DOCTYPE html>"));
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the model has no mechanism, nothing was recorded, a position was
    /// not recorded, a pattern matches nothing, or there is too much to show.
    pub fn view(&self, options: &ViewOptions) -> Outcome<String> {
        let model = self.model().inner().model();
        self.check_view(options)?;
        let title = options.title.as_deref().unwrap_or(&model.name);
        let (mut data, _) = self.scene(MOMENTS, &BTreeSet::new())?;
        data["plots"] = Value::Array(self.plots(&options.plots, MOMENTS)?);
        Ok(page(title, "", &data))
    }

    /// A page like that of [`view`](Self::view) that follows this run while it
    /// goes on. A program serves it: the page asks for the newest picture at
    /// `next?after=NUMBER` beside its own address, and gets that of
    /// [`Picture::to_json`](super::Picture::to_json), also with `"over": true` if
    /// it is the last one. For a page that is loaded again there are also the
    /// present `"pace"`, and `"inputs"` with the last `value` and `unit` that a
    /// reader gave, by name. The page sends the wishes of the reader as JSON to `do`:
    /// `{"paused": true}`, `{"pace": 0.5}` or `null` for none, `{"stop": true}`,
    /// and `{"name": "load", "value": 3, "unit": "N"}`.
    ///
    /// `rustscape run --watch` does this. Whoever else does should give the page
    /// only to those who may see and change the run.
    ///
    /// # Errors
    ///
    /// Fails if the model has no mechanism, its bodies have too many triangles, or
    /// the run cannot start.
    pub fn watch_page(&mut self, watch: &super::Watch, title: Option<&str>) -> Outcome<String> {
        let mut data: Value = serde_json::from_str(&self.shapes()?)
            .map_err(|problem| wrong("internal", problem.to_string()))?;
        let names: Vec<Vec<String>> =
            self.model().inner().model().scenes.iter().map(crate::Scene::needed).collect();
        let mut places = Vec::new();
        for (scene, names) in self.model().inner().model().scenes.iter().zip(&names) {
            let values: Outcome<Vec<f64>> =
                names.iter().map(|name| self.value(name, None)).collect();
            places.extend(scene.scenery.poses(&values?)?);
        }
        data["times"] = json!(doubles(&[self.time()]));
        data["poses"] = json!(singles(numbers(&places)));
        data["bends"] = json!(self.bends_now(&self.strands_now()));
        let model = self.model();
        let plot = |own: &Channel| -> Outcome<Value> {
            // Pictures have SI units.
            let at = |value: f64| model.from_si(&own.name, value, &own.unit);
            let offset = at(0.0)?;
            Ok(json!({
                "name": own.name, "unit": own.unit, "times": "", "values": "",
                "offset": offset, "factor": at(1.0)? - offset
            }))
        };
        data["plots"] = watch.variables().iter().map(plot).collect::<Outcome<Value>>()?;
        let input = |own: &Channel| -> Outcome<Value> {
            let value = self.value(&own.name, Some(&own.unit))?;
            Ok(json!({ "name": own.name, "unit": own.unit, "value": value }))
        };
        let inputs = [model.inputs(), model.parameters()].concat();
        data["live"] = json!({
            "pace": watch.pace(),
            "paused": watch.is_paused(),
            "inputs": inputs.iter().map(input).collect::<Outcome<Vec<Value>>>()?
        });
        Ok(page(title.unwrap_or(model.name()), "; connect-src 'self'", &data))
    }

    /// What a program needs to draw the motion itself, as JSON: the page of
    /// [`view`](Self::view) has the same data.
    ///
    /// Lists of numbers are bytes in base 64, with the lowest byte first.
    ///
    /// - `times`: the moments in seconds, as `f64`.
    /// - `poses`: for each moment and each body seven numbers as `f32`, the
    ///   position `x`, `y`, `z` in metres and the turn as a quaternion `i`, `j`,
    ///   `k`, `w`.
    /// - `bodies`: for each body its `name`, its `radius` around its origin and
    ///   its `facets`. Those have `points` and `normals` as `f32`, `triangles` as
    ///   `u32`, a `color` of red, green, blue and opacity from 0 to 1, and
    ///   whether they are `endless`, as the ground is.
    /// - `sea`, if a mechanism is in the sea: its `waves` with five numbers as `f64`
    ///   for each, and its `soft_start`. The numbers are the frequency in rad/s, the
    ///   amplitude in m, the phase, and the wave number along x and along y in rad/m,
    ///   as in [`SurfaceWave`](crate::SurfaceWave), which says how high the water is.
    ///   If several mechanisms have a sea, this is that of the first.
    /// - `strands`, if there are mooring lines whose points are recorded. Each has its
    ///   `name`, its `diameter`, its `color`, its `ends` as the number of a body with a
    ///   point in the axes of that body, and how many points are `between` them.
    /// - `bends`: for each moment, `x`, `y` and `z` as `f32` of all these points, one
    ///   line after the other.
    ///
    /// # Errors
    ///
    /// Fails like [`view`](Self::view).
    pub fn motion(&self) -> Outcome<String> {
        self.check_view(&ViewOptions::default())?;
        Ok(self.scene(MOMENTS, &BTreeSet::new())?.0.to_string())
    }

    /// Writes the page of [`view`](Self::view) to a file, which usually ends in
    /// `.html`.
    ///
    /// # Errors
    ///
    /// Fails like [`view`](Self::view), or if the file cannot be written.
    pub fn save_view(&self, path: impl AsRef<Path>, options: &ViewOptions) -> Outcome<()> {
        let (path, page) = (path.as_ref(), self.view(options)?);
        std::fs::write(path, page).map_err(|problem| {
            let text = format!("cannot write `{}`: {problem}", path.display());
            wrong("unwritable", text).into()
        })
    }

    /// Finds out before a run whether [`view`](Self::view) can work with what is
    /// recorded.
    ///
    /// # Errors
    ///
    /// Fails if the model has no mechanism, a position is not recorded, the
    /// bodies have more than a million triangles, or the patterns match nothing
    /// or too much.
    pub fn check_view(&self, options: &ViewOptions) -> Outcome<()> {
        self.check_scenes()?;
        let scenes = &self.model().inner().model().scenes;
        let names: Vec<Vec<String>> = scenes.iter().map(crate::Scene::needed).collect();
        let lost: Vec<&str> = names.iter().flatten().map(String::as_str).collect();
        let lost: Vec<&str> =
            lost.into_iter().filter(|name| self.results.index(name).is_err()).collect();
        if let Some(name) = lost.first() {
            let others = match lost.len() - 1 {
                0 => String::new(),
                count => format!(" and {count} more"),
            };
            let text = format!("the view needs `{name}`{others}, which was not recorded");
            return Err(wrong("not-recorded", text).help("record all positions of joints").into());
        }
        self.chosen(&options.plots).map(drop)
    }

    /// Whether there are bodies, and not too many triangles for a page.
    pub(super) fn check_scenes(&self) -> Outcome<()> {
        let scenes = &self.model().inner().model().scenes;
        if scenes.is_empty() {
            let text = format!("`{}` has no mechanism to show", self.model().name());
            return Err(wrong("nothing-to-show", text).into());
        }
        let triangles: usize = scenes.iter().map(|own| own.scenery.triangles()).sum();
        if triangles > TRIANGLES {
            let text = format!("the bodies have {triangles} triangles, and a page {TRIANGLES}");
            return Err(wrong("too-large", text)
                .help("use simpler meshes for the pictures")
                .into());
        }
        Ok(())
    }

    /// Where all bodies are at the chosen moments, at most `most` of them, and what
    /// they look like. Also returns how many moments there are. `boxes` are the
    /// facets, counted through all bodies, for which a box is enough.
    fn scene(&self, most: usize, boxes: &BTreeSet<usize>) -> Outcome<(Value, usize)> {
        let scenes = &self.model().inner().model().scenes;
        let results = &self.results;
        let times = results.times()?;
        if times.is_empty() {
            let error = wrong("nothing-to-show", "nothing was recorded yet");
            return Err(error.help("run the simulation first").into());
        }
        let names: Vec<Vec<String>> = scenes.iter().map(crate::Scene::needed).collect();
        let count: usize = scenes.iter().map(|own| own.scenery.figures(1.0).len()).sum();
        let strands = self.strands_recorded();
        // A point has three numbers, and a place seven.
        let count = count + water::needed(&strands).count().div_ceil(7);
        let rows = moments(&times, most.min(PLACES / count.max(1)).max(2));
        // For each scene the places of its bodies at each moment.
        let mut poses: Vec<Vec<Vec<Pose>>> = Vec::new();
        for (scene, names) in scenes.iter().zip(&names) {
            let mut columns = Vec::new();
            for name in names {
                let series = results.series(name)?;
                columns.push(rows.iter().map(|row| series.si()[*row]).collect::<Vec<f64>>());
            }
            let at = |k: usize| columns.iter().map(|own| own[k]).collect::<Vec<f64>>();
            let own: Result<_, _> = (0..rows.len()).map(|k| scene.scenery.poses(&at(k))).collect();
            poses.push(own?);
        }
        let reach = poses.iter().flatten().flatten().map(|own| length(&own.position));
        let reach = reach.fold(0.0, f64::max);
        if reach > 1e30 {
            return Err(wrong("not-drawable", "a body is too far away for a picture").into());
        }
        let times: Vec<f64> = rows.iter().map(|row| times[*row]).collect();
        let places = (0..rows.len()).flat_map(|k| poses.iter().flat_map(move |own| &own[k]));
        let mut scene = json!({
            "times": doubles(&times),
            "poses": singles(numbers(places)),
            "bodies": self.bodies(reach, boxes)
        });
        water::add(&mut scene, scenes, &strands);
        if !strands.is_empty() {
            let mut columns = Vec::new();
            for name in water::needed(&strands) {
                let series = results.series(name)?;
                columns.push(rows.iter().map(|row| series.si()[*row]).collect::<Vec<f64>>());
            }
            let bends = (0..rows.len()).flat_map(|k| columns.iter().map(move |own| own[k]));
            scene["bends"] = json!(singles(bends));
        }
        Ok((scene, times.len()))
    }

    /// The mooring lines whose points were recorded.
    fn strands_recorded(&self) -> Vec<Strand> {
        let knows = |name: &str| self.results.index(name).is_ok();
        water::strands(&self.model().inner().model().scenes, knows)
    }

    /// The mooring lines whose points this run computes.
    pub(super) fn strands_now(&self) -> Vec<Strand> {
        let knows = |name: &str| self.run.symbol(name).is_some();
        water::strands(&self.model().inner().model().scenes, knows)
    }

    pub(super) fn bodies(&self, reach: f64, boxes: &BTreeSet<usize>) -> Vec<Value> {
        let (mut bodies, mut count) = (Vec::new(), 0);
        let mut shape = |own: &Facets| {
            count += 1;
            if boxes.contains(&(count - 1)) { facet(&bounded::boxed(own)) } else { facet(own) }
        };
        for scene in &self.model().inner().model().scenes {
            let size = scene.scenery.figures(1.0).iter().map(radius).fold(0.0, f64::max);
            let far = if reach + size > 0.0 { 1.5 * (reach + size) } else { 1.0 };
            for figure in scene.scenery.figures(far) {
                let name = super::live::body(&scene.path, &figure.name);
                bodies.push(json!({
                    "name": name,
                    "radius": radius(&figure),
                    "facets": figure.facets.iter().map(&mut shape).collect::<Vec<_>>()
                }));
            }
        }
        bodies
    }

    /// The variables to be plotted.
    fn chosen(&self, patterns: &[String]) -> Outcome<Vec<Channel>> {
        if patterns.is_empty() {
            return Ok(Vec::new());
        }
        let mut columns = self.results().columns();
        let names: Vec<&str> = columns.iter().map(|own| own.name.as_str()).collect();
        let patterns: Vec<&str> = patterns.iter().map(String::as_str).collect();
        let chosen = Selection::new(&patterns).choose(&names)?;
        if chosen.len() > PLOTS {
            let text = format!("{} variables match, and a page has {PLOTS} plots", chosen.len());
            return Err(wrong("too-large", text).help("choose fewer of them").into());
        }
        let chosen: Vec<bool> = names.iter().map(|name| chosen.contains(name)).collect();
        let mut chosen = chosen.into_iter();
        columns.retain(|_| chosen.next() == Some(true));
        Ok(columns)
    }

    /// The plots with at most `most` points each.
    fn plots(&self, patterns: &[String], most: usize) -> Outcome<Vec<Value>> {
        let (results, times) = (self.results(), self.results.times()?);
        let plot = |own: &Channel| -> Outcome<Value> {
            let values = results.values(&own.name, Some(&own.unit))?;
            let rows = outline(&values, most);
            let pick = |list: &[f64]| rows.iter().map(|row| list[*row]).collect::<Vec<f64>>();
            Ok(json!({
                "name": own.name,
                "unit": own.unit,
                "times": doubles(&pick(&times)),
                "values": doubles(&pick(&values))
            }))
        };
        self.chosen(patterns)?.iter().map(plot).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_64_follows_its_standard() {
        // The examples of RFC 4648, section 10.
        let known = ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg==", "Zm9vYmE=", "Zm9vYmFy"];
        for (length, expected) in known.iter().enumerate() {
            assert_eq!(packed(b"foobar"[..length].iter().copied()), *expected);
        }
    }

    #[test]
    fn chosen_moments_cover_the_time() {
        assert_eq!(moments(&[], 5), [0; 0]);
        assert_eq!(moments(&[0.0], 5), [0]);
        assert_eq!(moments(&[0.0, 1.0, 1.0, 1.0, 2.0], 5), [0, 3, 4]);
        // Many steps in a short time leave room for the others.
        let mut times: Vec<f64> = (0..1000).map(|k| f64::from(k) * 1e-6).collect();
        times.extend((1..=100).map(f64::from));
        let rows = moments(&times, 52);
        assert!(rows.len() <= 52 && rows.len() > 45, "{}", rows.len());
        assert_eq!((rows[0], *rows.last().unwrap()), (0, 1099));
        assert!(rows.windows(2).all(|pair| times[pair[1]] - times[pair[0]] < 4.1));
    }

    #[test]
    fn plots_keep_their_peaks() {
        let mut values = vec![0.0; 100_000];
        (values[1234], values[77_777]) = (5.0, -3.0);
        let rows = outline(&values, 1000);
        assert!(rows.len() <= 1000 && rows.contains(&1234) && rows.contains(&77_777));
        assert!(rows.windows(2).all(|pair| pair[0] < pair[1]));
        assert_eq!((rows[0], *rows.last().unwrap()), (0, 99_999));
    }
}
