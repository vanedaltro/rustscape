//! Mass, centre, inertia and triangles of solids against closed forms.

mod common;

use std::f64::consts::PI;

use common::{all_near, alone, changed, coded, model, near, only, refused, solid};
use rustscape_multibody::{Frame, MassProperties};
use rustscape_step::{Limits, Model, Solid};

/// Much closer than the 1e-4 that are promised.
const EXACT: f64 = 1e-9;

/// Compares with the same solid about its own axes, put into a place.
#[track_caller]
fn same(found: &Solid, expected: &MassProperties) {
    let density = 7850.0;
    let own = found.mass_properties(density).unwrap();
    let mass = density * expected.mass;
    near(own.mass, mass, EXACT * mass);
    let size = found.size();
    all_near(own.centre, expected.centre, EXACT * size);
    for (found, expected) in own.inertia.iter().zip(&expected.inertia) {
        all_near(*found, expected.map(|x| x * density), EXACT * mass * size * size);
    }
    let (volume, error) = found.volume().unwrap();
    near(volume, expected.mass, EXACT * volume);
    assert!(error < 1e-6, "{error}");
}

/// Triangles that are closed and near the surfaces.
#[track_caller]
fn meshed(own: &Solid) {
    let volume = own.volume().unwrap().0;
    let mesh = own.mesh(None).unwrap();
    assert!(mesh.is_closed());
    near(mesh.mass_properties(1.0).unwrap().mass, volume, 0.01 * volume);
    let fine = own.mesh(Some(1e-4 * own.size())).unwrap();
    assert!(fine.is_closed() && fine.triangles().len() >= mesh.triangles().len());
    near(fine.mass_properties(1.0).unwrap().mass, volume, 2e-3 * volume);
}

/// A frame whose z has this direction, for solids that are round about it.
fn upright(position: [f64; 3], z: [f64; 3]) -> Frame {
    let angle = z[2].clamp(-1.0, 1.0).acos();
    let axis = if angle.abs() < 1e-12 { [1.0, 0.0, 0.0] } else { [-z[1], z[0], 0.0] };
    Frame::at(position).turned(axis, angle)
}

#[test]
fn blocks_and_cylinders_are_exact() {
    let block = MassProperties::block(0.04 * 0.03 * 0.02, [0.04, 0.03, 0.02]);
    same(&solid("block"), &block.placed(&Frame::at([0.02, 0.015, 0.01])));
    let cylinder = MassProperties::cylinder(PI * 0.02 * 0.02 * 0.05, 0.02, 0.05);
    let cylinder = cylinder.placed(&Frame::at([0.0, 0.0, 0.025]));
    // One face with a seam in mm, and two halves in m.
    for name in ["cylinder", "cylinder-again"] {
        same(&solid(name), &cylinder);
    }
}

#[test]
fn balls_cones_and_rings_are_exact() {
    let ball = MassProperties::sphere(4.0 / 3.0 * PI * 0.05_f64.powi(3), 0.05);
    same(&solid("ball"), &ball.placed(&Frame::at([0.1, -0.2, 0.3])));

    let (radius, height) = (0.0254, 2.0 * 0.0254);
    let mass = PI * radius * radius * height / 3.0;
    let across = 3.0 / 80.0 * mass * (4.0 * radius * radius + height * height);
    let cone = MassProperties::principal(mass, [across, across, 0.3 * mass * radius * radius]);
    let z = [2.0 / 3.0, -1.0 / 3.0, 2.0 / 3.0];
    let centre = std::array::from_fn(|k| [0.0254, 0.0508, 0.0762][k] + z[k] * height / 4.0);
    same(&solid("cone"), &cone.placed(&upright(centre, z)));

    let (large, small) = (0.03_f64, 0.008_f64);
    let mass = 2.0 * PI * PI * large * small * small;
    let across = mass * (large * large / 2.0 + 5.0 / 8.0 * small * small);
    let along = mass * (large * large + 0.75 * small * small);
    let ring = MassProperties::principal(mass, [across, across, along]);
    same(&solid("ring"), &ring.placed(&upright([0.005, 0.0, 0.0], [0.0, 0.6, 0.8])));
}

/// Splines with weights, moved and turned curves, an ellipse and a hole.
#[test]
fn other_surfaces_and_curves_are_exact() {
    let model = model("many");
    let solids = model.parts()[0].solids();
    let names: Vec<&str> = solids.iter().map(Solid::name).collect();
    assert_eq!(names, ["round", "arch", "bowl", "slanted", "hollow"]);
    let round = MassProperties::cylinder(PI * 0.01 * 0.01 * 0.03, 0.01, 0.03);
    same(&solids[0], &round.placed(&Frame::at([0.0, 0.0, 0.015])));

    let volumes = [3e-6 * PI, 4e-6 / 3.0, 0.5e-6 * PI, 2e-6 * PI, 3.5e-6 / 3.0 * PI];
    let hole = 1.0 / 7.0;
    let centres = [
        [0.0, 0.0, 0.015],
        [0.01, 0.004, 0.005],
        [0.0, 0.0, 0.02 / 3.0],
        [0.000_625, 0.0, 0.010_156_25],
        [-0.002 * hole, -0.001 * hole, 0.0],
    ];
    for ((own, volume), centre) in solids.iter().zip(volumes).zip(centres) {
        let found = own.mass_properties(1.0).unwrap();
        near(found.mass, volume, EXACT * volume);
        all_near(found.centre, centre, EXACT * own.size());
    }
}

#[test]
fn triangles_are_closed() {
    for name in ["ball", "block", "cone", "cylinder", "cylinder-again", "ring"] {
        meshed(&solid(name));
    }
    for part in [model("many"), model("pins")].iter().flat_map(Model::parts) {
        part.solids().iter().for_each(meshed);
    }
    coded(solid("ball").mesh(Some(0.0)), "invalid-argument");
    coded(solid("ball").mesh(Some(f64::NAN)), "invalid-argument");
}

#[test]
fn a_mass_can_be_given_instead_of_a_density() {
    let own = solid("cylinder").with_mass(2.0).unwrap();
    let expected = MassProperties::cylinder(2.0, 0.02, 0.05);
    near(own.mass, 2.0, 1e-15);
    all_near(own.principal_moments(), expected.principal_moments(), 1e-12);
    for wrong in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        coded(solid("cylinder").with_mass(wrong), "invalid-argument");
        coded(solid("cylinder").mass_properties(wrong), "invalid-argument");
    }
}

#[test]
fn faces_have_names_colours_and_areas() {
    let own = solid("cylinder");
    assert_eq!(own.name(), "cylinder");
    assert_eq!(own.colour(), Some([0.2, 0.4, 0.8]));
    let faces = own.faces().unwrap();
    let kinds: Vec<&str> = faces.iter().map(|own| own.kind).collect();
    assert_eq!(kinds, ["a cylinder", "a plane", "a plane"]);
    assert_eq!(faces[2].name, "end");
    assert_eq!(faces[2].colour, Some([1.0, 0.0, 0.0]));
    assert_eq!(faces[1].colour, own.colour());
    near(faces[0].area, 2.0 * PI * 0.02 * 0.05, 1e-12);
    near(faces[2].area, PI * 0.02 * 0.02, 1e-12);
    all_near(faces[2].centre, [0.0, 0.0, 0.05], 1e-12);
}

#[test]
fn schemas_and_units_are_understood() {
    assert_eq!(model("block").schema(), "CONFIG_CONTROL_DESIGN");
    assert_eq!(model("cylinder").schema(), "AUTOMOTIVE_DESIGN");
    assert_eq!(model("ball").schema(), "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF");
    // A unit that is given counts more than that of the file.
    let limits = Limits { length_unit: Some(0.0254), ..Limits::default() };
    let inches = Model::read_with("block", common::text("block").as_bytes(), &limits).unwrap();
    near(only(&inches).volume().unwrap().0, 24_000.0 * 0.0254_f64.powi(3), 1e-9);
    // Without any unit the size is unknown.
    let units = "GLOBAL_UNIT_ASSIGNED_CONTEXT((#2,#6,#7))";
    let own = refused(&changed("cylinder", units, ""));
    assert_eq!(own.code.as_deref(), Some("step-incomplete"), "{own:?}");
    let limits = Limits { length_unit: Some(0.001), ..limits };
    let text = changed("cylinder", units, "");
    assert!(Model::read_with("cylinder", text.as_bytes(), &limits).is_ok());
    let limits = Limits { length_unit: Some(-1.0), ..limits };
    coded(Model::read_with("cylinder", text.as_bytes(), &limits), "invalid-argument");
}

#[test]
fn assemblies_place_their_parts() {
    let model = model("pins");
    let names: Vec<&str> = model.parts().iter().map(rustscape_step::Part::name).collect();
    assert_eq!(names, ["plate", "pin", "plate with pins"]);
    assert_eq!(model.roots(), [2]);
    assert_eq!(model.warnings(), []);
    let whole = &model.parts()[2];
    assert!(whole.solids().is_empty());
    let children: Vec<(usize, &str)> =
        whole.children().iter().map(|own| (own.part, own.name.as_str())).collect();
    assert_eq!(children, [(0, "base"), (1, "left pin"), (1, "right pin")]);
    // The right pin points down, so its middle is below its place.
    let pin = model.parts()[1].mass_properties(1000.0).unwrap();
    let places = whole.children().iter().skip(1).map(|own| pin.placed(&own.frame).centre);
    let places: Vec<[f64; 3]> = places.collect();
    all_near(places[0], [0.01, 0.01, 0.0075], 1e-12);
    all_near(places[1], [0.05, 0.01, 0.0075], 1e-12);
    // Holes are missing from the plate.
    let plate = model.parts()[0].mass_properties(1000.0).unwrap();
    near(plate.mass, 1000.0 * (0.06 * 0.02 * 0.006 - 2.0 * PI * 0.003 * 0.003 * 0.006), 1e-12);
    all_near(plate.centre, [0.03, 0.01, 0.003], 1e-12);
}

#[test]
fn an_assembly_that_contains_itself_is_refused() {
    let own = common::text("pins");
    // The plate becomes a part of the pins, and the pins of the plate.
    let use_of = own.lines().find(|line| line.contains("NEXT_ASSEMBLY")).unwrap();
    let ends: Vec<&str> = use_of.split(',').collect();
    let turned =
        use_of.replace(&format!("{},{}", ends[3], ends[4]), &format!("{},{}", ends[4], ends[3]));
    let second = use_of.replacen(use_of.split('=').next().unwrap(), "#9999", 1);
    let text = own.replace(use_of, &format!("{turned}\n{second}"));
    let found = Model::read("pins", text.as_bytes());
    let own = coded(found, "invalid-step");
    assert!(own.message.contains("`plate` contains itself"), "{own:?}");
}

#[test]
fn unknown_surfaces_name_the_part_and_the_surface() {
    let text = changed("cylinder", "CYLINDRICAL_SURFACE('',#17,20.)", "OFFSET_SURFACE('',#37,1.)");
    let own = refused(&text);
    assert_eq!(own.code.as_deref(), Some("step-unsupported"), "{own:?}");
    assert!(own.message.contains("cylinder"), "{own:?}");
    assert!(own.message.contains("#29") && own.message.contains("OFFSET_SURFACE"), "{own:?}");
}

#[test]
fn solids_that_are_not_closed_are_refused() {
    let own = Model::read("open", changed("cylinder", "(#36,#41,#46)", "(#36,#41)").as_bytes());
    let own = coded(only(&own.unwrap()).mass_properties(1.0), "open-solid");
    assert!(own.message.contains("`cylinder`") && own.message.contains("#25"), "{own:?}");
    assert!(own.help.is_some());
}

/// The side has the radius 20.4 while its edges have 20.
#[test]
fn surfaces_far_from_their_edges_name_the_face() {
    let text =
        changed("cylinder", "CYLINDRICAL_SURFACE('',#17,20.)", "CYLINDRICAL_SURFACE('',#17,20.4)");
    let own = only(&Model::read("inexact", text.as_bytes()).unwrap());
    let (volume, error) = own.volume().unwrap();
    let exact = PI * 0.02 * 0.02 * 0.05;
    assert!(error > 1e-3 && (volume / exact - 1.0).abs() < 2.0 * error, "{volume} {error}");
    let own = coded(own.mass_properties(1.0), "step-inexact");
    assert!(own.message.contains("#36") && own.message.contains("a cylinder"), "{own:?}");
}

/// Sheets are no solids. They are named and left out, or refused if there is
/// nothing else.
#[test]
fn other_shapes_are_named_and_left_out() {
    let sheet = "#900=SHELL_BASED_SURFACE_MODEL('',(#47));";
    let text = changed("cylinder", "'cylinder',(#48)", "'cylinder',(#48,#900)");
    let own = Model::read("sheet", text.replace("#48=", &format!("{sheet}\n#48=")).as_bytes());
    let own = own.unwrap();
    near(only(&own).volume().unwrap().0, PI * 0.02 * 0.02 * 0.05, 1e-12);
    assert_eq!(own.warnings().len(), 1);
    let warning = &own.warnings()[0];
    assert_eq!(warning.code.as_deref(), Some("step-unsupported"));
    assert!(warning.message.contains("SHELL_BASED_SURFACE_MODEL"), "{warning:?}");
    let text = changed("cylinder", "'cylinder',(#48)", "'cylinder',(#900)");
    let text = text.replace("#48=MANIFOLD_SOLID_BREP('cylinder',#47);", sheet);
    coded(Model::read("sheet", text.as_bytes()), "step-unsupported");
}

/// Corners, straight edges and flat faces for files that are made by a test.
#[derive(Default)]
struct Writer {
    lines: Vec<String>,
}

impl Writer {
    fn add(&mut self, record: &str) -> usize {
        self.lines.push(format!("#{}={record};", 200 + self.lines.len()));
        199 + self.lines.len()
    }

    fn point(&mut self, [x, y, z]: [f64; 3]) -> usize {
        self.add(&format!("CARTESIAN_POINT('',({x:?},{y:?},{z:?}))"))
    }

    fn direction(&mut self, [x, y, z]: [f64; 3]) -> usize {
        self.add(&format!("DIRECTION('',({x:?},{y:?},{z:?}))"))
    }

    fn corner(&mut self, at: [f64; 3]) -> usize {
        let point = self.point(at);
        self.add(&format!("VERTEX_POINT('',#{point})"))
    }

    fn axes(&mut self, at: [f64; 3], z: [f64; 3], x: [f64; 3]) -> usize {
        let (at, z, x) = (self.point(at), self.direction(z), self.direction(x));
        self.add(&format!("AXIS2_PLACEMENT_3D('',#{at},#{z},#{x})"))
    }

    fn edge(&mut self, a: usize, b: usize, curve: usize) -> usize {
        self.add(&format!("EDGE_CURVE('',#{a},#{b},#{curve},.T.)"))
    }

    fn polyline(&mut self, points: &[[f64; 3]]) -> usize {
        let points: Vec<String> =
            points.iter().map(|own| format!("#{}", self.point(*own))).collect();
        self.add(&format!("POLYLINE('',({}))", points.join(",")))
    }

    /// A face with its surface facing outwards and its edges around it.
    fn face(&mut self, surface: usize, edges: &[(usize, bool)]) -> usize {
        let mut uses = Vec::new();
        for (edge, along) in edges {
            let along = if *along { ".T." } else { ".F." };
            uses.push(format!("#{}", self.add(&format!("ORIENTED_EDGE('',*,*,#{edge},{along})"))));
        }
        let own = self.add(&format!("EDGE_LOOP('',({}))", uses.join(",")));
        let own = self.add(&format!("FACE_OUTER_BOUND('',#{own},.T.)"));
        self.add(&format!("ADVANCED_FACE('',(#{own}),#{surface},.T.)"))
    }

    fn plane(&mut self, at: [f64; 3], z: [f64; 3], x: [f64; 3]) -> usize {
        let axes = self.axes(at, z, x);
        self.add(&format!("PLANE('',#{axes})"))
    }

    fn solid(mut self, faces: &[usize]) -> Solid {
        let faces: Vec<String> = faces.iter().map(|own| format!("#{own}")).collect();
        let shell = self.add(&format!("CLOSED_SHELL('',({}))", faces.join(",")));
        let data = format!("#100=MANIFOLD_SOLID_BREP('',#{shell});\n{}", self.lines.join("\n"));
        only(&Model::read("made", alone(&data).as_bytes()).unwrap())
    }
}

const X: [f64; 3] = [1.0, 0.0, 0.0];
const UP: [f64; 3] = [0.0, 0.0, 1.0];
const DOWN: [f64; 3] = [0.0, 0.0, -1.0];

/// The ends of this long bar lie between an arc and its chord, which are
/// closer to each other than triangles usually are to the surfaces.
#[test]
fn faces_between_an_arc_and_its_chord_are_not_lost() {
    let (radius, angle, height) = (0.001_f64, 0.3_f64, 1.0);
    let (sin, cos) = angle.sin_cos();
    let mut file = Writer::default();
    let (mut corners, mut arcs, mut chords) = (Vec::new(), Vec::new(), Vec::new());
    for z in [0.0, height] {
        let ends = [[radius, 0.0, z], [radius * cos, radius * sin, z]];
        let [a, b] = ends.map(|own| file.corner(own));
        let axes = file.axes([0.0, 0.0, z], UP, X);
        let circle = file.add(&format!("CIRCLE('',#{axes},{radius:?})"));
        arcs.push(file.edge(a, b, circle));
        let chord = file.polyline(&ends);
        chords.push(file.edge(a, b, chord));
        corners.push([a, b]);
    }
    let sides =
        [[radius, 0.0], [radius * cos, radius * sin]].map(|[x, y]| [[x, y, 0.0], [x, y, height]]);
    let sides = [0, 1].map(|k| {
        let line = file.polyline(&sides[k]);
        file.edge(corners[0][k], corners[1][k], line)
    });
    let axes = file.axes([0.0; 3], UP, X);
    let round = file.add(&format!("CYLINDRICAL_SURFACE('',#{axes},{radius:?})"));
    let inwards = [-(angle / 2.0).cos(), -(angle / 2.0).sin(), 0.0];
    let flat = file.plane([radius, 0.0, 0.0], inwards, UP);
    let (top, bottom) = (file.plane([0.0, 0.0, height], UP, X), file.plane([0.0; 3], DOWN, X));
    let faces = [
        file.face(round, &[(arcs[0], true), (sides[1], true), (arcs[1], false), (sides[0], false)]),
        file.face(
            flat,
            &[(chords[0], false), (sides[0], true), (chords[1], true), (sides[1], false)],
        ),
        file.face(top, &[(arcs[1], true), (chords[1], false)]),
        file.face(bottom, &[(arcs[0], false), (chords[0], true)]),
    ];
    let own = file.solid(&faces);
    let volume = radius * radius * (angle - sin) / 2.0 * height;
    near(own.volume().unwrap().0, volume, 1e-7 * volume);
    assert!(own.mesh(None).unwrap().is_closed());
}

/// Near the tip, the edges go to the other side of the axis, by far less than
/// the file is exact. A direction that is taken there turns the face round.
#[test]
fn small_errors_at_a_pole_do_not_turn_a_face_round() {
    let volume = PI * 0.02 * 0.02 * 0.05 / 12.0;
    for hook in [0.0, 1e-5, 1e-4, 1e-3] {
        let own = quarter(hook);
        near(own.volume().unwrap().0, volume, 1e-5 * volume);
        let mesh = own.mesh(None).unwrap();
        near(mesh.mass_properties(1.0).unwrap().mass, volume, 0.01 * volume);
    }
}

/// A quarter of a cone. The curves of its sides begin at the tip in the
/// opposite direction, as strongly as `hook` tells.
fn quarter(hook: f64) -> Solid {
    let (radius, height) = (0.02, 0.05);
    let mut file = Writer::default();
    let tip = file.corner([0.0, 0.0, height]);
    let ends = [[radius, 0.0, 0.0], [0.0, radius, 0.0]];
    let feet = ends.map(|own| file.corner(own));
    let middle = file.corner([0.0; 3]);
    let sides = [0, 1].map(|k| {
        let at = |part: f64| [ends[k][0] * part, ends[k][1] * part, height * (1.0 - part)];
        let points = [0.0, -hook, 0.2, 0.6, 1.0].map(|part| format!("#{}", file.point(at(part))));
        let points = points.join(",");
        let line = file.add(&format!("BEZIER_CURVE('',4,({points}),.UNSPECIFIED.,.F.,.F.)"));
        file.edge(tip, feet[k], line)
    });
    let spokes = [0, 1].map(|k| {
        let line = file.polyline(&[[0.0; 3], ends[k]]);
        file.edge(middle, feet[k], line)
    });
    let line = file.polyline(&[[0.0; 3], [0.0, 0.0, height]]);
    let spine = file.edge(middle, tip, line);
    let axes = file.axes([0.0; 3], UP, X);
    let circle = file.add(&format!("CIRCLE('',#{axes},{radius:?})"));
    let arc = file.edge(feet[0], feet[1], circle);
    let down = file.axes([0.0; 3], DOWN, X);
    let angle = (radius / height).atan();
    let cone = file.add(&format!("CONICAL_SURFACE('',#{down},{radius:?},{angle:?})"));
    let bottom = file.plane([0.0; 3], DOWN, X);
    let first = file.plane([0.0; 3], [0.0, -1.0, 0.0], X);
    let second = file.plane([0.0; 3], [-1.0, 0.0, 0.0], UP);
    let faces = [
        file.face(cone, &[(arc, true), (sides[1], false), (sides[0], true)]),
        file.face(bottom, &[(arc, false), (spokes[0], false), (spokes[1], true)]),
        file.face(first, &[(spokes[0], true), (sides[0], false), (spine, false)]),
        file.face(second, &[(spine, true), (sides[1], true), (spokes[1], false)]),
    ];
    file.solid(&faces)
}

/// Some programs list a solid in two shapes of one part, and link the shape of
/// an assembly to those of its parts.
#[test]
fn a_solid_counts_once() {
    let first = "#53=ADVANCED_BREP_SHAPE_REPRESENTATION('cylinder',(#48),#9);";
    let more = format!(
        "{first}\n#901=SHAPE_REPRESENTATION('',(#48),#9);\n\
         #902=SHAPE_REPRESENTATION_RELATIONSHIP('','',#53,#901);\n\
         #910=PRODUCT('whole','whole','',(#10));\n#911=PRODUCT_DEFINITION_FORMATION('','',#910);\n\
         #912=PRODUCT_DEFINITION('design','',#911,#11);\n#913=PRODUCT_DEFINITION_SHAPE('','',#912);\n\
         #914=SHAPE_REPRESENTATION('whole',(),#9);\n\
         #915=SHAPE_DEFINITION_REPRESENTATION(#913,#914);\n\
         #916=SHAPE_REPRESENTATION_RELATIONSHIP('','',#914,#53);"
    );
    let own = Model::read("twice", changed("cylinder", first, &more).as_bytes()).unwrap();
    let counts: Vec<(&str, usize)> =
        own.parts().iter().map(|part| (part.name(), part.solids().len())).collect();
    assert_eq!(counts, [("cylinder", 1), ("whole", 0)]);
}
