//! Writes small STEP files with assemblies, as CAD programs do.

use std::fmt::Write as _;

/// A cylinder that stands on another one: its radius and height.
pub type Step = (f64, f64);

/// A prism along z with holes through it and round studs on its top.
#[derive(Clone, Default)]
pub struct Block {
    /// Its corners, anticlockwise as seen from above.
    pub outline: Vec<[f64; 2]>,
    pub height: f64,
    /// Middle and radius.
    pub holes: Vec<([f64; 2], f64)>,
    pub studs: Vec<([f64; 2], Vec<Step>)>,
}

impl Block {
    pub fn new(outline: &[[f64; 2]], height: f64) -> Self {
        Self { outline: outline.to_vec(), height, ..Self::default() }
    }

    /// From one corner to the opposite one.
    pub fn from_to([a, b]: [f64; 2], [c, d]: [f64; 2], height: f64) -> Self {
        Self::new(&[[a, b], [c, b], [c, d], [a, d]], height)
    }

    pub fn hole(mut self, at: [f64; 2], radius: f64) -> Self {
        self.holes.push((at, radius));
        self
    }

    pub fn stud(mut self, at: [f64; 2], steps: &[Step]) -> Self {
        self.studs.push((at, steps.to_vec()));
        self
    }
}

/// Where a part is: its origin, its axis z and its axis x.
#[derive(Clone, Copy)]
pub struct Place(pub [f64; 3], pub [f64; 3], pub [f64; 3]);

impl Place {
    pub fn at(x: f64, y: f64, z: f64) -> Self {
        Self([x, y, z], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])
    }

    /// Turned about z by an angle in rad.
    pub fn turned(x: f64, y: f64, z: f64, angle: f64) -> Self {
        Self([x, y, z], [0.0, 0.0, 1.0], [angle.cos(), angle.sin(), 0.0])
    }
}

/// How a part is put in its place.
#[derive(Clone, Copy)]
pub enum How {
    Plain(Place),
    /// By an operator with a factor, and mirrored or not.
    Operator(Place, f64, bool),
}

impl From<Place> for How {
    fn from(own: Place) -> Self {
        Self::Plain(own)
    }
}

/// A part of the file: its definition, and its shape.
#[derive(Clone, Copy)]
pub struct Id(usize, usize);

pub struct Drawing {
    data: String,
    last: usize,
}

const CONTEXT: usize = 9;

impl Drawing {
    /// In mm, or in inch.
    pub fn new(inch: bool) -> Self {
        let mut own = Self { data: String::new(), last: 0 };
        own.add("APPLICATION_CONTEXT('mechanical design')");
        own.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
        own.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
        own.add("LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#2)");
        own.add("DIMENSIONAL_EXPONENTS(1.,0.,0.,0.,0.,0.,0.)");
        own.add("(CONVERSION_BASED_UNIT('INCH',#4)LENGTH_UNIT()NAMED_UNIT(#5))");
        own.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
        let unit = if inch { 6 } else { 2 };
        own.add(&format!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-7),#{unit},'','')"));
        own.add(&format!(
            "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#8))\
             GLOBAL_UNIT_ASSIGNED_CONTEXT((#{unit},#3,#7))REPRESENTATION_CONTEXT('',''))"
        ));
        own.add("PRODUCT_CONTEXT('',#1,'mechanical')");
        own.add("PRODUCT_DEFINITION_CONTEXT('part definition',#1,'design')");
        own
    }

    fn add(&mut self, record: &str) -> usize {
        self.last += 1;
        writeln!(self.data, "#{}={record};", self.last).unwrap();
        self.last
    }

    fn vector(&mut self, kind: &str, [x, y, z]: [f64; 3]) -> usize {
        self.add(&format!("{kind}('',({x:?},{y:?},{z:?}))"))
    }

    fn point(&mut self, at: [f64; 3]) -> usize {
        self.vector("CARTESIAN_POINT", at)
    }

    fn axes(&mut self, at: [f64; 3], z: [f64; 3], x: [f64; 3]) -> usize {
        let at = self.point(at);
        let [z, x] = [z, x].map(|own| self.vector("DIRECTION", own));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{at},#{z},#{x})"))
    }

    fn corner(&mut self, at: [f64; 3]) -> usize {
        let at = self.point(at);
        self.add(&format!("VERTEX_POINT('',#{at})"))
    }

    /// A straight edge between two corners.
    fn line(&mut self, ends: [(usize, [f64; 3]); 2]) -> usize {
        let [(a, from), (b, to)] = ends;
        let way: [f64; 3] = std::array::from_fn(|k| to[k] - from[k]);
        let start = self.point(from);
        let along = self.vector("DIRECTION", way);
        let along = self.add(&format!("VECTOR('',#{along},1.)"));
        let line = self.add(&format!("LINE('',#{start},#{along})"));
        self.add(&format!("EDGE_CURVE('',#{a},#{b},#{line},.T.)"))
    }

    /// A circle around z, with its corner.
    fn circle(&mut self, [x, y]: [f64; 2], z: f64, radius: f64) -> (usize, usize) {
        let corner = self.corner([x + radius, y, z]);
        let axes = self.axes([x, y, z], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let circle = self.add(&format!("CIRCLE('',#{axes},{radius:?})"));
        (self.add(&format!("EDGE_CURVE('',#{corner},#{corner},#{circle},.T.)")), corner)
    }

    fn face(&mut self, surface: usize, loops: &[Vec<(usize, bool)>], same: bool) -> usize {
        let mut bounds = Vec::new();
        for (k, own) in loops.iter().enumerate() {
            let edges: Vec<String> = own
                .iter()
                .map(|(edge, along)| {
                    let along = if *along { "T" } else { "F" };
                    format!("#{}", self.add(&format!("ORIENTED_EDGE('',*,*,#{edge},.{along}.)")))
                })
                .collect();
            let list = self.add(&format!("EDGE_LOOP('',({}))", edges.join(",")));
            let kind = if k == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" };
            bounds.push(format!("#{}", self.add(&format!("{kind}('',#{list},.T.)"))));
        }
        let same = if same { "T" } else { "F" };
        self.add(&format!("ADVANCED_FACE('',({}),#{surface},.{same}.)", bounds.join(",")))
    }

    fn plane(&mut self, at: [f64; 3], z: [f64; 3], x: [f64; 3]) -> usize {
        let axes = self.axes(at, z, x);
        self.add(&format!("PLANE('',#{axes})"))
    }

    /// The side of a cylinder between two circles.
    fn side(
        &mut self,
        at: [f64; 2],
        radius: f64,
        ends: [(usize, usize, f64); 2],
        out: bool,
    ) -> usize {
        let [(low, a, from), (high, b, to)] = ends;
        let x = at[0] + radius;
        let seam = self.line([(a, [x, at[1], from]), (b, [x, at[1], to])]);
        let axes = self.axes([at[0], at[1], from], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let surface = self.add(&format!("CYLINDRICAL_SURFACE('',#{axes},{radius:?})"));
        let around = if out {
            vec![(low, true), (seam, true), (high, false), (seam, false)]
        } else {
            vec![(low, false), (seam, true), (high, true), (seam, false)]
        };
        self.face(surface, &[around], out)
    }

    fn solid(&mut self, name: &str, own: &Block) -> usize {
        const UP: [f64; 3] = [0.0, 0.0, 1.0];
        const X: [f64; 3] = [1.0, 0.0, 0.0];
        let count = own.outline.len();
        let mut faces = Vec::new();
        let rims = [0.0, own.height].map(|z| {
            let at = |k: usize| [own.outline[k % count][0], own.outline[k % count][1], z];
            let corners: Vec<usize> = (0..count).map(|k| self.corner(at(k))).collect();
            let edges: Vec<usize> = (0..count)
                .map(|k| self.line([(corners[k], at(k)), (corners[(k + 1) % count], at(k + 1))]))
                .collect();
            (corners, edges)
        });
        let [(low, below), (high, above)] = &rims;
        let up: Vec<usize> = (0..count)
            .map(|k| {
                let [x, y] = own.outline[k];
                self.line([(low[k], [x, y, 0.0]), (high[k], [x, y, own.height])])
            })
            .collect();
        for k in 0..count {
            let next = (k + 1) % count;
            let ([a, b], [c, d]) = (own.outline[k], own.outline[next]);
            let far = (c - a).hypot(d - b);
            let along = [(c - a) / far, (d - b) / far, 0.0];
            let plane = self.plane([a, b, 0.0], [along[1], -along[0], 0.0], along);
            let around =
                vec![(below[k], true), (up[next], true), (above[k], false), (up[k], false)];
            faces.push(self.face(plane, &[around], true));
        }
        let mut bottom = vec![below.iter().rev().map(|own| (*own, false)).collect::<Vec<_>>()];
        let mut top = vec![above.iter().map(|own| (*own, true)).collect::<Vec<_>>()];
        for (at, radius) in &own.holes {
            let ends = [0.0, own.height].map(|z| {
                let (edge, corner) = self.circle(*at, z, *radius);
                (edge, corner, z)
            });
            bottom.push(vec![(ends[0].0, true)]);
            top.push(vec![(ends[1].0, false)]);
            faces.push(self.side(*at, *radius, ends, false));
        }
        for (at, steps) in &own.studs {
            let mut z = own.height;
            let mut before: Option<(usize, f64)> = None;
            for (radius, height) in steps {
                let (edge, corner) = self.circle(*at, z, *radius);
                let low = (edge, corner, z);
                match before {
                    None => top.push(vec![(edge, false)]),
                    Some((old, inner)) => {
                        // A ring that looks up or down.
                        let shoulder = inner > *radius;
                        let way = if shoulder { UP } else { [0.0, 0.0, -1.0] };
                        let plane = self.plane([at[0], at[1], z], way, X);
                        let loops = if shoulder {
                            [vec![(old, true)], vec![(edge, false)]]
                        } else {
                            [vec![(edge, false)], vec![(old, true)]]
                        };
                        faces.push(self.face(plane, &loops, true));
                    }
                }
                z += height;
                let (edge, corner) = self.circle(*at, z, *radius);
                faces.push(self.side(*at, *radius, [low, (edge, corner, z)], true));
                before = Some((edge, *radius));
            }
            let plane = self.plane([at[0], at[1], z], UP, X);
            let last = before.unwrap().0;
            faces.push(self.face(plane, &[vec![(last, true)]], true));
        }
        let plane = self.plane([0.0; 3], [0.0, 0.0, -1.0], X);
        faces.push(self.face(plane, &bottom, true));
        let plane = self.plane([0.0, 0.0, own.height], UP, X);
        faces.push(self.face(plane, &top, true));
        let faces: Vec<String> = faces.iter().map(|own| format!("#{own}")).collect();
        let shell = self.add(&format!("CLOSED_SHELL('',({}))", faces.join(",")));
        self.add(&format!("MANIFOLD_SOLID_BREP('{name}',#{shell})"))
    }

    fn product(&mut self, name: &str, kind: &str, items: &str) -> Id {
        let product = self.add(&format!("PRODUCT('{name}','{name}','',(#10))"));
        let formation = self.add(&format!("PRODUCT_DEFINITION_FORMATION('','',#{product})"));
        let own = self.add(&format!("PRODUCT_DEFINITION('design','',#{formation},#11)"));
        let shape = self.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{own})"));
        let items = self.add(&format!("{kind}('{name}',({items}),#{CONTEXT})"));
        self.add(&format!("SHAPE_DEFINITION_REPRESENTATION(#{shape},#{items})"));
        Id(own, items)
    }

    pub fn part(&mut self, name: &str, own: &Block) -> Id {
        let solid = self.solid(name, own);
        self.product(name, "ADVANCED_BREP_SHAPE_REPRESENTATION", &format!("#{solid}"))
    }

    /// An assembly of parts with the names of their uses.
    pub fn assembly(&mut self, name: &str, parts: &[(Id, &str, How)]) -> Id {
        let origin = self.axes([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let own = self.product(name, "SHAPE_REPRESENTATION", &format!("#{origin}"));
        for (part, name, how) in parts {
            let change = match how {
                How::Plain(Place(at, z, x)) => {
                    let to = self.axes(*at, *z, *x);
                    self.add(&format!("ITEM_DEFINED_TRANSFORMATION('','',#{origin},#{to})"))
                }
                How::Operator(Place(at, z, x), factor, mirrored) => {
                    let sign = if *mirrored { -1.0 } else { 1.0 };
                    let y = [
                        sign * (z[1] * x[2] - z[2] * x[1]),
                        sign * (z[2] * x[0] - z[0] * x[2]),
                        sign * (z[0] * x[1] - z[1] * x[0]),
                    ];
                    let at = self.point(*at);
                    let [x, y, z] = [*x, y, *z].map(|own| self.vector("DIRECTION", own));
                    self.add(&format!(
                        "CARTESIAN_TRANSFORMATION_OPERATOR_3D('','','',#{x},#{y},#{at},{factor:?},\
                         #{z})"
                    ))
                }
            };
            let used = self.add(&format!(
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE('{name}','{name}','',#{},#{},$)",
                own.0, part.0
            ));
            let shape = self.add(&format!("PRODUCT_DEFINITION_SHAPE('','',#{used})"));
            let place = self.add(&format!(
                "(REPRESENTATION_RELATIONSHIP('','',#{},#{})\
                 REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{change})\
                 SHAPE_REPRESENTATION_RELATIONSHIP())",
                part.1, own.1
            ));
            self.add(&format!("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{place},#{shape})"));
        }
        own
    }

    pub fn text(&self) -> String {
        format!(
            "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('test file of rustscape'),'2;1');\n\
             FILE_NAME('assembly.step','2026-12-26T00:00:00',(''),(''),'','','');\n\
             FILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n\
             {}ENDSEC;\nEND-ISO-10303-21;\n",
            self.data
        )
    }
}

/// A plate with a hole, and a wing whose pin turns in it. Faces on both sides
/// keep it from sliding.
pub fn hinge() -> Drawing {
    hinge_with(20.0, [20.0, 20.0], 5.0)
}

/// The same with a plate of another width, or its hole in another place or of
/// another size.
pub fn hinge_with(half: f64, hole: [f64; 2], radius: f64) -> Drawing {
    let mut own = Drawing::new(false);
    let frame = Block::from_to([0.0, 0.0], [2.0 * half, 40.0], 10.0).hole(hole, radius);
    let frame = own.part("frame", &frame);
    let wing = Block::from_to([-8.0, -8.0], [60.0, 8.0], 5.0);
    let wing = own.part("wing", &wing.stud([0.0, 0.0], &[(radius - 0.1, 10.0), (8.0, 3.0)]));
    let at = Place::turned(hole[0], hole[1], -5.0, 0.5).into();
    own.assembly("door", &[(frame, "frame", Place::at(0.0, 0.0, 0.0).into()), (wing, "wing", at)]);
    own
}

/// A rail in the form of a C, and a block that slides in it along z.
pub fn slider() -> Drawing {
    let mut own = Drawing::new(false);
    let rail = [
        [-20.0, -10.0],
        [20.0, -10.0],
        [20.0, 10.0],
        [5.0, 10.0],
        [5.0, 6.0],
        [15.0, 6.0],
        [15.0, -5.0],
        [-15.0, -5.0],
        [-15.0, 6.0],
        [-5.0, 6.0],
        [-5.0, 10.0],
        [-20.0, 10.0],
    ];
    let rail = own.part("rail", &Block::new(&rail, 200.0));
    let sled = own.part("sled", &Block::from_to([-14.9, -4.9], [14.9, 5.9], 40.0));
    let lies = Place([0.0, 0.0, 50.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let at = Place([30.0, 0.0, 50.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    own.assembly("track", &[(rail, "rail", lies.into()), (sled, "sled", at.into())]);
    own
}

/// The lengths of a four-bar linkage in mm: the base, the crank, the coupler
/// and the rocker.
pub const BARS: [f64; 4] = [100.0, 30.0, 80.0, 60.0];

/// Where the crank stands in the file, in rad.
pub const CRANK: f64 = 0.7;

/// The directions of the coupler and the rocker of [`BARS`] for one of the
/// crank, from the two circles in which they meet.
pub fn four_bar_angles(crank: f64) -> [f64; 2] {
    let [base, first, second, third] = BARS;
    let pin = [first * crank.cos(), first * crank.sin()];
    let far = (base - pin[0]).hypot(pin[1]);
    let to_pivot = (-pin[1]).atan2(base - pin[0]);
    let lift = (second * second + far * far - third * third) / (2.0 * second * far);
    let coupler = to_pivot + lift.acos();
    let end = [pin[0] + second * coupler.cos(), pin[1] + second * coupler.sin()];
    [coupler, end[1].atan2(end[0] - base)]
}

pub fn four_bar() -> Drawing {
    four_bar_with(true)
}

/// The same, perhaps without its crank.
pub fn four_bar_with(with_crank: bool) -> Drawing {
    const PIN: [Step; 2] = [(3.0, 5.0), (5.0, 2.0)];
    let mut own = Drawing::new(false);
    let [base, a, b, c] = BARS;
    let bar = |far: f64| Block::from_to([-6.0, -6.0], [far + 6.0, 6.0], 5.0);
    let plate = own.part("base", &bar(base).stud([0.0, 0.0], &PIN).stud([base, 0.0], &PIN));
    let crank = &bar(a).hole([0.0, 0.0], 3.05).stud([a, 0.0], &PIN);
    let crank = with_crank.then(|| own.part("crank", crank));
    let coupler = own.part("coupler", &bar(b).hole([0.0, 0.0], 3.05).hole([b, 0.0], 3.05));
    let rocker = own.part("rocker", &bar(c).hole([0.0, 0.0], 3.05).stud([c, 0.0], &PIN));
    let [along, swing] = four_bar_angles(CRANK);
    let joint = [a * CRANK.cos(), a * CRANK.sin()];
    let mut parts = vec![
        (plate, "base", Place::at(0.0, 0.0, 0.0).into()),
        (coupler, "coupler", Place::turned(joint[0], joint[1], 10.0, along).into()),
        (rocker, "rocker", Place::turned(base, 0.0, 5.0, swing).into()),
    ];
    if let Some(crank) = crank {
        parts.insert(1, (crank, "crank", Place::turned(0.0, 0.0, 5.0, CRANK).into()));
    }
    own.assembly("four-bar", &parts);
    own
}

/// Two legs, each with two feet, on a table, in mm or inch. Names repeat, and
/// some are no names in Scape.
pub fn nested(inch: bool) -> Drawing {
    let mut own = Drawing::new(inch);
    let top = own.part("table top (oak)", &Block::from_to([0.0, 0.0], [10.0, 6.0], 1.0));
    let post = own.part("end", &Block::from_to([0.0, 0.0], [1.0, 1.0], 8.0));
    let foot = own.part("foot", &Block::new(&[[0.0, 0.0], [3.0, 0.0], [0.0, 1.0]], 0.5));
    let leg = [
        (post, "end", Place::at(0.0, 0.0, 0.0).into()),
        (foot, "NAUO7", Place::turned(1.0, 0.0, 0.0, 0.3).into()),
        (foot, "NAUO8", Place([0.0, 1.0, 0.0], [0.0, 1.0, 0.0], [0.6, 0.0, 0.8]).into()),
    ];
    let leg = own.assembly("leg", &leg);
    let tilted = Place([9.0, 2.0, -7.0], [0.0, -0.6, 0.8], [1.0, 0.0, 0.0]);
    let all = [
        (top, "top", Place::at(0.0, 0.0, 1.0).into()),
        (leg, "leg", Place::at(0.0, 0.0, -7.0).into()),
        (leg, "leg", tilted.into()),
    ];
    own.assembly("table", &all);
    own
}

/// A stand, an arm that turns on it, and two weights that turn below the arm.
/// Both parts of the weights have the name `weight`. In the changed file, the
/// first weight is higher, and the file has the second one before it.
pub fn arm(changed: bool) -> Drawing {
    let mut own = Drawing::new(false);
    let stand = Block::from_to([0.0, 0.0], [60.0, 40.0], 10.0).hole([20.0, 20.0], 5.0);
    let stand = own.part("stand", &stand);
    let arm = Block::from_to([-10.0, -10.0], [150.0, 10.0], 5.0)
        .hole([100.0, 0.0], 3.0)
        .hole([140.0, 0.0], 3.0)
        .stud([0.0, 0.0], &[(4.95, 10.0), (8.0, 3.0)]);
    let arm = own.part("arm", &arm);
    let mut weight = |half: f64, height: f64| {
        let own_shape = Block::from_to([-half, -half], [half, half], height);
        own.part("weight", &own_shape.stud([0.0, 0.0], &[(2.95, 5.0), (5.0, 2.0)]))
    };
    let (near, far);
    if changed {
        far = weight(9.0, 8.0);
        near = weight(6.0, 9.0);
    } else {
        near = weight(6.0, 6.0);
        far = weight(9.0, 8.0);
    }
    let high = if changed { 9.0 } else { 6.0 };
    let parts = [
        (stand, "stand", Place::at(0.0, 0.0, 0.0).into()),
        (arm, "arm", Place::at(20.0, 20.0, -5.0).into()),
        (near, "near", Place::at(120.0, 20.0, -5.0 - high).into()),
        (far, "far", Place::at(160.0, 20.0, -13.0).into()),
    ];
    own.assembly("robot", &parts);
    own
}

/// How far the pendulum of [`clock`] is from hanging down, in rad.
pub const SWING: f64 = 0.5;

/// A wall with a hole, a bar whose pin turns in it about a level axis, and a
/// bob on a second pin of the bar. In the changed file, the bob is larger and
/// there is a hook on the wall.
pub fn clock(changed: bool) -> Drawing {
    let mut own = Drawing::new(false);
    let wall = Block::from_to([0.0, 0.0], [80.0, 60.0], 10.0).hole([40.0, 45.0], 5.0);
    let wall = own.part("wall", &wall);
    let bar = Block::from_to([-6.0, -6.0], [120.0, 6.0], 4.0)
        .stud([0.0, 0.0], &[(4.9, 10.0), (8.0, 3.0)])
        .stud([110.0, 0.0], &[(3.9, 12.0), (6.0, 3.0)]);
    let bar = own.part("bar", &bar);
    let half = if changed { 25.0 } else { 20.0 };
    let bob = Block::from_to([-half, -half], [half, half], 12.0).hole([0.0, 0.0], 4.0);
    let bob = own.part("bob", &bob);
    // The axes z of all parts are level, out of the wall.
    let out = [0.0, -1.0, 0.0];
    let along = [SWING.sin(), 0.0, -SWING.cos()];
    let mut parts = vec![
        (wall, "wall", Place([0.0; 3], out, [1.0, 0.0, 0.0]).into()),
        (bar, "bar", Place([40.0, 4.0, 45.0], out, along).into()),
        (bob, "bob", {
            let at = [40.0 + 110.0 * along[0], 0.0, 45.0 + 110.0 * along[2]];
            Place(at, out, along).into()
        }),
    ];
    if changed {
        let hook = own.part("hook", &Block::from_to([0.0, 0.0], [10.0, 10.0], 5.0));
        parts.push((hook, "hook", Place([0.0, 0.0, 70.0], out, [1.0, 0.0, 0.0]).into()));
    }
    own.assembly("clock", &parts);
    own
}

/// A robot of a base, two links and a gripper, each on a pin of the one before
/// or in its hole. The axes are level. It is an example of the documentation.
pub fn robot() -> Drawing {
    let mut own = Drawing::new(false);
    let foot = [[0.0, 0.0], [160.0, 0.0], [160.0, 20.0], [115.0, 20.0]];
    let head = [[105.0, 260.0], [55.0, 260.0], [45.0, 20.0], [0.0, 20.0]];
    let base = Block::new(&[foot, head].concat(), 40.0).hole([80.0, 230.0], 12.0);
    let base = own.part("base", &base);
    let upper = Block::from_to([-25.0, -25.0], [325.0, 25.0], 20.0)
        .stud([0.0, 0.0], &[(11.9, 40.0), (18.0, 5.0)])
        .stud([300.0, 0.0], &[(9.9, 25.0), (15.0, 5.0)]);
    let upper = own.part("upper_arm", &upper);
    let fore = Block::from_to([-20.0, -20.0], [270.0, 20.0], 25.0)
        .hole([0.0, 0.0], 10.0)
        .hole([250.0, 0.0], 8.0);
    let fore = own.part("forearm", &fore);
    let below = [[-20.0, -20.0], [20.0, -20.0], [35.0, -35.0], [90.0, -35.0], [90.0, -22.0]];
    let above = [[90.0, 22.0], [90.0, 35.0], [35.0, 35.0], [20.0, 20.0], [-20.0, 20.0]];
    let jaws = [&below[..], &[[40.0, -22.0], [40.0, 22.0]], &above].concat();
    let jaws = Block::new(&jaws, 20.0).stud([0.0, 0.0], &[(7.9, 25.0), (12.0, 4.0)]);
    let jaws = own.part("gripper", &jaws);

    let out = [0.0, -1.0, 0.0];
    let along = |degrees: f64| {
        let angle = degrees.to_radians();
        [angle.cos(), 0.0, angle.sin()]
    };
    let after = |[x, y, z]: [f64; 3], [a, _, c]: [f64; 3], far: f64| [x + far * a, y, z + far * c];
    let (first, second, third) = (along(60.0), along(-30.0), along(-75.0));
    let shoulder = [80.0, 20.0, 230.0];
    let elbow = after(shoulder, first, 300.0);
    let wrist = after(elbow, second, 250.0);
    let parts = [
        (base, "base", Place([0.0; 3], out, [1.0, 0.0, 0.0]).into()),
        (upper, "upper_arm", Place(shoulder, out, first).into()),
        (fore, "forearm", Place([elbow[0], 0.0, elbow[2]], out, second).into()),
        (jaws, "gripper", Place(wrist, out, third).into()),
    ];
    own.assembly("robot_arm", &parts);
    own
}
