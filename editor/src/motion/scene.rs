//! What the engine says about the motion of mechanisms: the bodies as triangles,
//! and where they are at each moment.

use std::cell::{Cell, RefCell};

use serde::Deserialize;

use super::water::{Sea, Strand};

/// Three numbers: a place in metres or a direction.
pub type Vector = [f32; 3];
/// A turn as a quaternion `i`, `j`, `k`, `w`.
pub type Turn = [f32; 4];

pub fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: Vector, b: Vector) -> Vector {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn plus(a: Vector, b: Vector, share: f32) -> Vector {
    [a[0] + share * b[0], a[1] + share * b[1], a[2] + share * b[2]]
}

pub fn minus(a: Vector, b: Vector) -> Vector {
    plus(a, b, -1.0)
}

/// Where a body is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub place: Vector,
    pub turn: Turn,
}

impl Pose {
    /// A direction of the body, seen from outside.
    pub fn turned(&self, own: Vector) -> Vector {
        let [i, j, k, w] = self.turn;
        let axis = [i, j, k];
        let inner = plus(cross(axis, own), own, w);
        plus(own, cross(axis, inner), 2.0)
    }

    /// A place outside, seen from the body.
    pub fn seen(&self, place: Vector) -> Vector {
        let [i, j, k, w] = self.turn;
        Self { turn: [-i, -j, -k, w], ..*self }.turned(minus(place, self.place))
    }

    /// The pose between two others, where `share` goes from 0 to 1.
    fn between(self, next: Self, share: f32) -> Self {
        let mix = |a: f32, b: f32| a + share * (b - a);
        // The same turn has two quaternions. The nearer one is meant.
        let same: f32 = self.turn.iter().zip(next.turn).map(|(a, b)| a * b).sum();
        let sign = if same < 0.0 { -1.0 } else { 1.0 };
        let mut turn = [0.0; 4];
        for (own, (a, b)) in turn.iter_mut().zip(self.turn.into_iter().zip(next.turn)) {
            *own = mix(a, sign * b);
        }
        let size = turn.iter().map(|own| own * own).sum::<f32>().sqrt();
        if size > 0.0 {
            turn = turn.map(|own| own / size);
        }
        let mut place = [0.0; 3];
        for (own, (a, b)) in place.iter_mut().zip(self.place.into_iter().zip(next.place)) {
            *own = mix(a, b);
        }
        Self { place, turn }
    }
}

/// A part of the surface of a body with one colour.
#[derive(Clone, Debug, Default)]
pub struct Facets {
    pub points: Vec<Vector>,
    pub normals: Vec<Vector>,
    pub triangles: Vec<[u32; 3]>,
    /// Red, green, blue and opacity, from 0 to 1.
    pub color: [f32; 4],
    /// Whether it goes on for ever, as the ground does. It gets lines then.
    pub endless: bool,
}

/// A body of a mechanism.
#[derive(Clone, Debug, Default)]
pub struct Body {
    pub name: String,
    /// How far it reaches from its origin, without endless surfaces.
    pub radius: f32,
    pub facets: Vec<Facets>,
    /// How many of its triangles each face has, one after the other, if the
    /// engine says that.
    pub faces: Vec<u32>,
}

/// The lowest and the highest corner of a box that has nothing in it.
const NOTHING: (Vector, Vector) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);

/// Makes a box larger, so that a place is in it.
fn widen(low: &mut Vector, high: &mut Vector, place: Vector) {
    for (axis, at) in place.into_iter().enumerate() {
        low[axis] = low[axis].min(at);
        high[axis] = high[axis].max(at);
    }
}

impl Body {
    /// The triangles of the face to which this one belongs: the first and the one
    /// after the last.
    pub fn face(&self, triangle: u32) -> (u32, u32) {
        let mut first = 0;
        for count in &self.faces {
            if triangle < first + count {
                return (first, first + count);
            }
            first += count;
        }
        (triangle, triangle + 1)
    }

    /// The corners of a box around the body, without endless surfaces.
    fn corners(&self) -> Vec<Vector> {
        let (mut low, mut high) = NOTHING;
        for own in self.facets.iter().filter(|own| !own.endless).flat_map(|own| &own.points) {
            widen(&mut low, &mut high, *own);
        }
        if low[0] > high[0] {
            return Vec::new();
        }
        let end =
            |corner: usize, axis: usize| if corner >> axis & 1 == 0 { low } else { high }[axis];
        (0..8).map(|own| [0, 1, 2].map(|axis| end(own, axis))).collect()
    }
}

/// A place on a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// The number of the body.
    pub body: usize,
    /// The number of the triangle among all of the body.
    pub triangle: u32,
    pub place: Vector,
}

/// How many times `to` it is from a place to a triangle, if it is in the way.
fn crossed(from: Vector, to: Vector, [a, b, c]: [Vector; 3]) -> Option<f32> {
    let (side, other) = (minus(b, a), minus(c, a));
    let across = cross(to, other);
    let area = dot(side, across);
    if area == 0.0 {
        return None;
    }
    let first = minus(from, a);
    let share = dot(first, across) / area;
    let turned = cross(first, side);
    let second = dot(to, turned) / area;
    let far = dot(other, turned) / area;
    (share >= 0.0 && second >= 0.0 && share + second <= 1.0 && far > 0.0).then_some(far)
}

/// The moments of a motion.
#[derive(Clone, Debug, Default)]
struct Film {
    times: Vec<f64>,
    /// For each moment those of all bodies.
    poses: Vec<Pose>,
    /// For each moment the points of all lines without their ends.
    bends: Vec<Vector>,
}

impl Film {
    /// The last moment that is not after a time, and how far it is to the next one, from
    /// 0 to 1.
    fn row(&self, time: f64) -> (usize, f32) {
        let row = self.times.partition_point(|own| *own <= time).saturating_sub(1);
        let Some(next) = self.times.get(row + 1) else { return (row, 0.0) };
        #[expect(clippy::cast_possible_truncation, reason = "a share")]
        let share = ((time - self.times[row]) / (next - self.times[row])).clamp(0.0, 1.0) as f32;
        (row, share)
    }
}

/// The most moments of a run that goes on. After that, every second one goes.
const MOST: usize = 3000;

/// The motion of all bodies.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// It becomes longer while a run goes on, for everybody who has the scene.
    film: RefCell<Film>,
    live: Cell<bool>,
    pub bodies: Vec<Body>,
    /// The surface of the water, if the bodies are in the sea.
    pub sea: Option<Sea>,
    /// The mooring lines.
    pub strands: Vec<Strand>,
}

/// Bytes from a text in base 64.
fn bytes(text: &str) -> Option<Vec<u8>> {
    let digit = |own: u8| {
        Some(match own {
            b'A'..=b'Z' => own - b'A',
            b'a'..=b'z' => own - b'a' + 26,
            b'0'..=b'9' => own - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    };
    let text = text.trim_end_matches('=');
    let mut all = Vec::with_capacity(text.len() * 3 / 4);
    for group in text.as_bytes().chunks(4) {
        let mut whole = 0;
        for own in group {
            whole = whole << 6 | u32::from(digit(*own)?);
        }
        whole <<= 6 * (4 - group.len());
        all.extend(&whole.to_be_bytes()[1..group.len()]);
    }
    Some(all)
}

/// Numbers of `N` bytes each, with the lowest byte first.
fn numbers<const N: usize, T>(text: &str, read: fn([u8; N]) -> T) -> Option<Vec<T>> {
    let bytes = bytes(text)?;
    let (all, rest) = bytes.as_chunks::<N>();
    rest.is_empty().then(|| all.iter().map(|own| read(*own)).collect())
}

/// Numbers in groups of three.
fn triples<T: Copy>(text: &str, read: fn([u8; 4]) -> T) -> Option<Vec<[T; 3]>> {
    let all = numbers(text, read)?;
    let (all, rest) = all.as_chunks::<3>();
    rest.is_empty().then(|| all.to_vec())
}

#[derive(Deserialize)]
struct RawFacets {
    points: String,
    normals: String,
    triangles: String,
    color: [f32; 4],
    endless: bool,
}

#[derive(Deserialize)]
struct RawBody {
    name: String,
    radius: f32,
    facets: Vec<RawFacets>,
    #[serde(default)]
    faces: Vec<u32>,
}

impl RawBody {
    fn read(&self) -> Option<Body> {
        Some(Body {
            name: self.name.clone(),
            radius: self.radius,
            facets: self.facets.iter().map(Facets::read).collect::<Option<_>>()?,
            faces: self.faces.clone(),
        })
    }
}

/// Places with turns, each of seven numbers.
fn places_of(text: &str) -> Option<Vec<Pose>> {
    let all = numbers(text, f32::from_le_bytes)?;
    let (all, rest) = all.as_chunks::<7>();
    let pose =
        |[x, y, z, i, j, k, w]: &[f32; 7]| Pose { place: [*x, *y, *z], turn: [*i, *j, *k, *w] };
    rest.is_empty().then(|| all.iter().map(pose).collect())
}

#[derive(Deserialize)]
struct RawSea {
    waves: String,
    soft_start: f64,
}

impl RawSea {
    fn read(&self) -> Option<Sea> {
        let all = numbers(&self.waves, f64::from_le_bytes)?;
        let (waves, rest) = all.as_chunks::<5>();
        let own = Sea { waves: waves.to_vec(), soft_start: self.soft_start };
        rest.is_empty().then_some(own)
    }
}

/// What does not change during a run.
#[derive(Deserialize)]
struct RawBodies {
    bodies: Vec<RawBody>,
    #[serde(default)]
    sea: Option<RawSea>,
    #[serde(default)]
    strands: Vec<Strand>,
}

impl RawBodies {
    /// All of it, without any moment.
    fn read(self) -> Option<Scene> {
        let bodies = self.bodies.iter().map(RawBody::read).collect::<Option<Vec<_>>>()?;
        let sea = self.sea.map(|own| own.read().ok_or(())).transpose().ok()?;
        let is_there = |own: &(usize, Vector)| own.0 < bodies.len();
        let whole = self.strands.iter().flat_map(|own| &own.ends).all(is_there);
        whole.then(|| Scene { bodies, sea, strands: self.strands, ..Scene::default() })
    }
}

#[derive(Deserialize)]
struct Raw {
    times: String,
    poses: String,
    #[serde(default)]
    bends: String,
    #[serde(flatten)]
    still: RawBodies,
}

impl Facets {
    fn read(own: &RawFacets) -> Option<Self> {
        let points = triples(&own.points, f32::from_le_bytes)?;
        let normals = triples(&own.normals, f32::from_le_bytes)?;
        let triangles = triples(&own.triangles, u32::from_le_bytes)?;
        let is_there = |corner: &u32| (*corner as usize) < points.len();
        let whole = points.len() == normals.len() && triangles.iter().flatten().all(is_there);
        let own = Self { points, normals, triangles, color: own.color, endless: own.endless };
        whole.then_some(own)
    }
}

impl Scene {
    /// Reads what `Simulation::motion` of the engine gives.
    pub fn read(text: &str) -> Result<Self, String> {
        let raw: Raw = serde_json::from_str(text)
            .map_err(|problem| format!("The motion could not be read: {problem}"))?;
        Self::made(raw).ok_or_else(|| "The motion could not be read".to_owned())
    }

    fn made(raw: Raw) -> Option<Self> {
        let times = numbers(&raw.times, f64::from_le_bytes)?;
        let poses = places_of(&raw.poses)?;
        let bends = triples(&raw.bends, f32::from_le_bytes)?;
        let own = raw.still.read()?;
        let whole = !times.is_empty()
            && poses.len() == times.len() * own.bodies.len()
            && bends.len() == times.len() * own.bends();
        whole.then_some(Self { film: RefCell::new(Film { times, poses, bends }), ..own })
    }

    /// How many points all lines have between their ends.
    fn bends(&self) -> usize {
        self.strands.iter().map(|own| own.between).sum()
    }

    /// The bodies of a run that goes on, from `Simulation::shapes` of the
    /// engine. Their places come with [`add`](Self::add).
    pub fn begin(text: &str) -> Result<Self, String> {
        let raw: RawBodies = serde_json::from_str(text)
            .map_err(|problem| format!("The bodies could not be read: {problem}"))?;
        let own = raw.read().ok_or_else(|| "The bodies could not be read".to_owned())?;
        Ok(Self { live: Cell::new(true), ..own })
    }

    /// Adds the places of all bodies at a moment and the points of all lines, as the
    /// engine gives them. Those that do not fit are left out.
    pub fn add(&self, time: f64, places: &str, bends: &str) {
        let Some(new) = places_of(places).filter(|own| own.len() == self.bodies.len()) else {
            return;
        };
        let count = self.bends();
        let Some(points) = triples(bends, f32::from_le_bytes).filter(|own| own.len() == count)
        else {
            return;
        };
        let mut film = self.film.borrow_mut();
        while film.times.last().is_some_and(|own| *own >= time) {
            film.times.pop();
        }
        let kept = film.times.len() * self.bodies.len();
        film.poses.truncate(kept);
        let kept = film.times.len() * count;
        film.bends.truncate(kept);
        film.times.push(time);
        film.poses.extend(new);
        film.bends.extend(points);
        if film.times.len() > MOST {
            let (count, last) = (self.bodies.len().max(1), film.times.len() - 1);
            let stays = |moment: usize| moment.is_multiple_of(2) || moment == last;
            let mut moment = 0..;
            film.times.retain(|_| moment.next().is_some_and(stays));
            let mut place = 0..;
            film.poses.retain(|_| place.next().is_some_and(|own: usize| stays(own / count)));
            let (count, mut place) = (self.bends().max(1), 0..);
            film.bends.retain(|_| place.next().is_some_and(|own: usize| stays(own / count)));
        }
    }

    /// Whether there will be more of it.
    pub fn is_live(&self) -> bool {
        self.live.get()
    }

    /// There will be no more.
    pub fn end(&self) {
        self.live.set(false);
    }

    /// How many moments there are.
    pub fn len(&self) -> usize {
        self.film.borrow().times.len()
    }

    /// Bodies that do not move.
    #[cfg(test)]
    pub fn still(bodies: Vec<Body>, poses: Vec<Pose>) -> Self {
        let film = RefCell::new(Film { times: vec![0.0], poses, bends: Vec::new() });
        Self { film, bodies, ..Self::default() }
    }

    /// The first thing that somebody sees who looks from a place in a direction.
    pub fn hit(&self, time: f64, from: Vector, to: Vector) -> Option<Hit> {
        let mut nearest: Option<(f32, Hit)> = None;
        for (number, (body, pose)) in self.bodies.iter().zip(self.poses_at(time)).enumerate() {
            // The body stays at its place and the look is turned instead.
            let from = pose.seen(from);
            let to = Pose { place: [0.0; 3], ..pose }.seen(to);
            let mut triangle = 0;
            for facets in &body.facets {
                for corners in &facets.triangles {
                    let corners = corners.map(|own| facets.points[own as usize]);
                    if let Some(far) = crossed(from, to, corners)
                        && nearest.as_ref().is_none_or(|own| far < own.0)
                    {
                        let inside = plus(from, to, far);
                        let place = plus(pose.turned(inside), pose.place, 1.0);
                        nearest = Some((far, Hit { body: number, triangle, place }));
                    }
                    triangle += 1;
                }
            }
        }
        nearest.map(|own| own.1)
    }

    /// The first and the last moment.
    pub fn ends(&self) -> (f64, f64) {
        let film = self.film.borrow();
        (film.times.first().copied().unwrap_or(0.0), film.times.last().copied().unwrap_or(0.0))
    }

    fn poses_of<'f>(&self, film: &'f Film, moment: usize) -> &'f [Pose] {
        let count = self.bodies.len();
        film.poses.get(moment * count..(moment + 1) * count).unwrap_or_default()
    }

    /// Where all bodies are at a time.
    pub fn poses_at(&self, time: f64) -> Vec<Pose> {
        let film = self.film.borrow();
        let (row, share) = film.row(time);
        let own = self.poses_of(&film, row);
        if share == 0.0 {
            return own.to_vec();
        }
        let mix = |(a, b): (&Pose, &Pose)| a.between(*b, share);
        own.iter().zip(self.poses_of(&film, row + 1)).map(mix).collect()
    }

    /// The points of all lines at a time with their ends, which move with the bodies.
    pub fn strung(&self, time: f64, poses: &[Pose]) -> Vec<Vec<Vector>> {
        let (film, count) = (self.film.borrow(), self.bends());
        let (row, share) = film.row(time);
        let points = |row: usize| film.bends.get(row * count..(row + 1) * count);
        let Some(first) = points(row) else { return Vec::new() };
        let second = points(row + 1).filter(|_| share > 0.0).unwrap_or(first);
        let mut inner = first.iter().zip(second).map(|(a, b)| plus(*a, minus(*b, *a), share));
        let end = |(body, place): (usize, Vector)| {
            let pose = poses.get(body)?;
            Some(plus(pose.turned(place), pose.place, 1.0))
        };
        let line = |own: &Strand| {
            let between: Vec<Vector> = inner.by_ref().take(own.between).collect();
            end(own.ends[0]).into_iter().chain(between).chain(end(own.ends[1])).collect()
        };
        self.strands.iter().map(line).collect()
    }

    /// The middle and the size of everything that moves, over the whole time.
    pub fn room(&self) -> (Vector, f32) {
        const LOOKS: usize = 200;
        let corners: Vec<Vec<Vector>> = self.bodies.iter().map(Body::corners).collect();
        let (mut low, mut high) = NOTHING;
        let film = self.film.borrow();
        for moment in (0..film.times.len()).step_by((film.times.len() / LOOKS).max(1)) {
            for (corners, pose) in corners.iter().zip(self.poses_of(&film, moment)) {
                for corner in corners {
                    widen(&mut low, &mut high, plus(pose.turned(*corner), pose.place, 1.0));
                }
            }
        }
        if low[0] > high[0] {
            return ([0.0; 3], 1.0);
        }
        let across = minus(high, low);
        let size = dot(across, across).sqrt();
        (plus(low, across, 0.5), if size > 0.0 { size } else { 1.0 })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packed(bytes: &[u8]) -> String {
        const LETTERS: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut text = String::new();
        for group in bytes.chunks(3) {
            let at = |k: usize| u32::from(group.get(k).copied().unwrap_or(0));
            let all = at(0) << 16 | at(1) << 8 | at(2);
            for k in 0..=group.len() {
                text.push(char::from(LETTERS[(all >> (18 - 6 * k) & 63) as usize]));
            }
        }
        text
    }

    /// Two bodies at two moments, of which the second one moves and turns.
    pub fn example() -> Scene {
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let still = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        // The other quaternion of a quarter around z.
        let turned = [2.0, 0.0, 0.0, 0.0, 0.0, -half, -half];
        let poses = [still, still, still, turned].concat();
        let triangle = [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]].concat();
        let up = [[0.0_f32, 0.0, 1.0]; 3].concat();
        let singles =
            |own: &[f32]| packed(&own.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>());
        let times: Vec<u8> = [0.0_f64, 1.0].iter().flat_map(|x| x.to_le_bytes()).collect();
        let corners: Vec<u8> = [0_u32, 1, 2].iter().flat_map(|x| x.to_le_bytes()).collect();
        let facets = serde_json::json!([{"points": singles(&triangle), "normals": singles(&up),
            "triangles": packed(&corners), "color": [1.0, 0.0, 0.0, 1.0], "endless": false}]);
        let text = serde_json::json!({"times": packed(&times), "poses": singles(&poses), "bodies": [
            {"name": "a", "radius": 1.0, "facets": facets}, {"name": "b", "radius": 1.0, "facets": facets}]});
        Scene::read(&text.to_string()).unwrap()
    }

    #[test]
    fn base_64_follows_its_standard() {
        // The examples of RFC 4648, section 10.
        let known = ["", "Zg==", "Zm8=", "Zm9v", "Zm9vYg==", "Zm9vYmE=", "Zm9vYmFy"];
        for (length, text) in known.iter().enumerate() {
            assert_eq!(bytes(text).unwrap(), &b"foobar"[..length]);
        }
        assert_eq!(bytes("a b"), None);
    }

    #[test]
    fn bodies_are_between_their_places_at_other_times() {
        let own = example();
        assert_eq!((own.ends(), own.bodies[0].facets[0].triangles[0]), ((0.0, 1.0), [0, 1, 2]));
        let half = own.poses_at(0.5)[1];
        assert_eq!(half.place, [1.0, 0.0, 0.0]);
        let x = half.turned([1.0, 0.0, 0.0]);
        let slope = std::f32::consts::FRAC_1_SQRT_2;
        assert!((x[0] - slope).abs() < 1e-6 && (x[1] - slope).abs() < 1e-6, "{x:?}");
        for (time, x) in [(-1.0, 0.0), (9.0, 2.0)] {
            assert_eq!(own.poses_at(time)[1].place[0], x);
        }
        let (middle, size) = own.room();
        let near = |a: f32, b: f32| (a - b).abs() < 1e-6;
        assert!(middle.iter().zip([1.0, 0.5, 0.0]).all(|(a, b)| near(*a, b)), "{middle:?}");
        assert!(near(size, 5.0_f32.sqrt()), "{size}");
    }

    #[test]
    fn a_run_that_goes_on_makes_the_film_longer() {
        let own = Scene { live: Cell::new(true), film: RefCell::default(), ..example() };
        let places = |x: f32| {
            let one = [x, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0].map(f32::to_le_bytes).concat();
            packed(&[one.clone(), one].concat())
        };
        for moment in 0..10_000_u16 {
            own.add(f64::from(moment), &places(f32::from(moment)), "");
        }
        assert!((1000..=MOST).contains(&own.len()), "{}", own.len());
        assert_eq!(own.ends(), (0.0, 9999.0));
        assert_eq!(own.poses_at(9999.0)[1].place[0], 9999.0);
        assert!((own.poses_at(5000.5)[0].place[0] - 5000.5).abs() < 0.01);
        // The same moment again replaces it, and nonsense changes nothing.
        own.add(9999.0, &places(1.0), "");
        own.add(20_000.0, "AAAA", "");
        own.add(20_000.0, &places(1.0), &places(1.0));
        assert_eq!((own.ends().1, own.poses_at(1e9)[0].place[0]), (9999.0, 1.0));
        assert!(own.is_live() && Scene::begin("{}").is_err());
    }

    /// Two bodies on their way, a line with one point between them, and one wave.
    #[test]
    fn a_line_goes_with_its_bodies() {
        let place = |x: f32| [x, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0].map(f32::to_le_bytes).concat();
        let point = |x: f32| packed(&[x, 5.0, -1.0].map(f32::to_le_bytes).concat());
        let two = |x: f32| packed(&[place(x), place(x + 10.0)].concat());
        let wave = packed(&[0.5, 2.0, 0.0, 0.1, 0.0].map(f64::to_le_bytes).concat());
        let body = r#"{"name":"a","radius":1,"facets":[]}"#;
        let line = r#"{"name":"l","diameter":0.1,"color":[1,1,1,1],
            "ends":[[0,[0,0,2]],[1,[1,0,0]]],"between":1}"#;
        let sea = format!(r#"{{"waves":"{wave}","soft_start":3.5}}"#);
        let own = Scene::begin(&format!(
            r#"{{"bodies":[{body},{body}],"sea":{sea},"strands":[{line}]}}"#
        ))
        .unwrap();
        let water = own.sea.as_ref().unwrap();
        assert_eq!((&*water.waves, water.soft_start), (&[[0.5, 2.0, 0.0, 0.1, 0.0]][..], 3.5));
        own.add(0.0, &two(0.0), &point(4.0));
        own.add(1.0, &two(7.0), &point(7.0));
        // A moment again, and one without the points.
        own.add(1.0, &two(1.0), &point(6.0));
        own.add(2.0, &two(1.0), "");
        assert_eq!(own.len(), 2);
        let at = |time: f64| own.strung(time, &own.poses_at(time));
        assert_eq!(at(0.0), [[[0.0, 0.0, 2.0], [4.0, 5.0, -1.0], [11.0, 0.0, 0.0]]]);
        assert_eq!(at(0.5), [[[0.5, 0.0, 2.0], [5.0, 5.0, -1.0], [11.5, 0.0, 0.0]]]);
        assert_eq!(at(9.0), [[[1.0, 0.0, 2.0], [6.0, 5.0, -1.0], [12.0, 0.0, 0.0]]]);
        // A line at a body that is not there.
        let wrong = format!(r#"{{"bodies":[{body}],"strands":[{line}]}}"#);
        assert!(Scene::begin(&wrong).is_err());
    }

    #[test]
    fn a_look_meets_the_nearest_triangle() {
        let own = example();
        let down = |at: f64, x: f32, y: f32| own.hit(at, [x, y, 5.0], [0.0, 0.0, -1.0]);
        let first = down(1.0, 0.25, 0.25).unwrap();
        assert_eq!((first.body, first.triangle, first.place), (0, 0, [0.25, 0.25, 0.0]));
        // The second one is turned by a quarter and reaches from 2 to 1.
        let place = down(1.0, 1.75, 0.25).unwrap();
        assert!(place.body == 1 && (place.place[0] - 1.75).abs() < 1e-6, "{place:?}");
        assert_eq!((down(1.0, 2.25, 0.25), down(0.0, 0.75, 0.75)), (None, None));
        assert_eq!(own.hit(0.0, [0.2, 0.2, 5.0], [0.0, 0.0, 1.0]), None);
        let body = Body { faces: vec![2, 1, 3], ..Body::default() };
        assert_eq!(
            [0, 1, 2, 5, 9].map(|own| body.face(own)),
            [(0, 2), (0, 2), (2, 3), (3, 6), (9, 10)]
        );
    }

    #[test]
    fn data_that_do_not_fit_are_refused() {
        for own in [
            "{}",
            r#"{"times":"","poses":"","bodies":[]}"#,
            r#"{"times":"!","poses":"","bodies":[]}"#,
        ] {
            assert!(Scene::read(own).is_err(), "{own}");
        }
    }
}
