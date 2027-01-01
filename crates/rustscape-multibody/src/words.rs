//! The words with which other languages describe mechanisms.

use std::sync::LazyLock;

use rustscape_ir::{Count, ItemClass, Setting, Wants, Word};

const LENGTH: &[&str] = &["m"];
const ANGLE: &[&str] = &["rad"];
const NUMBER: &[&str] = &["1"];
const MASS: &[&str] = &["kg"];
const TURN: [&str; 3] = ["roll", "pitch", "yaw"];

/// All kinds of items.
pub(crate) static WORDS: LazyLock<Vec<Word>> = LazyLock::new(|| {
    let mut words = bodies();
    words.extend(joints());
    words.extend(constraints());
    words.extend(others());
    words.extend(waters());
    words.extend(seas());
    words.extend(moorings());
    words.extend(shapes());
    for word in &mut words {
        word.results = results(word.class, &word.name);
    }
    words
});

fn setting(name: &str, wants: Wants, needed: bool, text: &str) -> Setting {
    Setting { name: name.into(), wants, needed, text: text.into() }
}

fn must(name: &str, wants: Wants, text: &str) -> Setting {
    setting(name, wants, true, text)
}

fn may(name: &str, wants: Wants, text: &str) -> Setting {
    setting(name, wants, false, text)
}

fn one(unit: &'static [&'static str]) -> Wants {
    Wants::Numbers(unit, Count::One)
}

fn three(unit: &'static [&'static str]) -> Wants {
    Wants::Numbers(unit, Count::Exactly(3))
}

fn word(class: ItemClass, name: &str, text: &str, settings: Vec<Setting>) -> Word {
    Word { class, name: name.into(), text: text.into(), settings, results: Vec::new() }
}

fn angles(of: &str) -> String {
    let [roll, pitch, yaw] = TURN;
    format!(
        "Turns of {of} about the fixed axes x, y and z, one after the other: {roll}, {pitch}, {yaw}."
    )
}

/// Where something is on a body.
fn placed(turns: bool) -> Vec<Setting> {
    let mut list =
        vec![may("at", three(LENGTH), "Its centre on the body; the origin if left out.")];
    if turns {
        list.push(may("turn", three(ANGLE), &angles("its axes")));
    }
    list
}

fn color() -> Setting {
    let text = "Red, green, blue and perhaps opacity from 0 to 1, for pictures.";
    may("color", Wants::Numbers(NUMBER, Count::Any), text)
}

/// The settings of simple shapes.
fn shape(name: &str) -> Vec<Setting> {
    let radius = || must("radius", one(LENGTH), "Its radius.");
    match name {
        "sphere" => vec![radius()],
        "block" => vec![must("size", three(LENGTH), "Its edges along x, y and z.")],
        "cylinder" => vec![radius(), must("height", one(LENGTH), "Its length along z.")],
        "capsule" => {
            vec![
                radius(),
                must("height", one(LENGTH), "Its length along z without the round ends."),
            ]
        }
        _ => Vec::new(),
    }
}

/// The file of a mesh.
fn file() -> Vec<Setting> {
    let file = "A file with triangles, STL, OBJ or glTF, or a part of a STEP file, as in \
                `'gearbox.step#lever'`. Its path begins where this text is, and does not leave \
                that folder.";
    let scale = "The length that a unit in the file has, such as `{1, 'mm'}`; 1 m if left out. \
                 A STEP file says it itself.";
    vec![must("file", Wants::File, file), may("scale", one(LENGTH), scale)]
}

fn mesh() -> Word {
    let mut settings = file();
    settings.extend([
        may("density", one(&["kg/m^3"]), "What a volume of it weighs. This or `mass` is needed."),
        may("mass", one(MASS), "Its mass, spread evenly over its volume."),
        may("at", three(LENGTH), "Where the origin of the file is on the body."),
        may("turn", three(ANGLE), &angles("its axes")),
        color(),
    ]);
    let text = "A solid with the closed surface that a file has, which gives its centre of mass \
                and its inertia.";
    word(ItemClass::Body, "mesh", text, settings)
}

fn beam() -> Word {
    let two = |unit| Wants::Numbers(unit, Count::Exactly(2));
    let settings = vec![
        must("length", one(LENGTH), "Its length."),
        may("radius", one(LENGTH), "The radius of a round cross section."),
        may("inner", one(LENGTH), "The inner radius, if it is a tube."),
        may("size", two(LENGTH), "The edges of a rectangular cross section along y and z."),
        may("area", one(&["m^2"]), "The area of another cross section."),
        may(
            "bending",
            two(&["m^4"]),
            "The second moments of that area about the axes y and z through its centre.",
        ),
        may(
            "torsion",
            one(&["m^4"]),
            "Its constant of torsion: what the shear modulus is multiplied with.",
        ),
        may(
            "shear",
            two(&["m^2"]),
            "The areas that carry shear along y and z; without them it does not shear.",
        ),
        must("young", one(&["Pa"]), "Young's modulus of its material."),
        may("poisson", one(NUMBER), "Poisson's ratio of its material; 0.3 if left out."),
        must("density", one(&["kg/m^3"]), "The density of its material."),
        may(
            "damping",
            one(&["s"]),
            "A vibration with the angular frequency w gets the damping ratio `damping * w / 2`. \
             If left out, only waves as short as two sections are suppressed. The first vibrations \
             with 10 sections then get 0.004 in bending and 0.05 in twist and stretch.",
        ),
        may("sections", one(NUMBER), "How many elastic sections it has; 10 if left out."),
        color(),
    ];
    let text = "A beam from the origin along x that stretches, bends and twists. What is fixed to \
                it moves with the nearest end of a section. The section `k` of a beam `arm` \
                records the force `arm_k.fx`, `fy`, `fz` and the torque `tx`, `ty`, `tz` in its \
                middle, from 1 at the start.";
    word(ItemClass::Body, "beam", text, settings)
}

fn bodies() -> Vec<Word> {
    let mass = || must("mass", one(MASS), "Its mass.");
    let solid = |name: &str, text: &str| {
        let mut settings = vec![mass()];
        settings.extend(shape(name));
        settings.extend(placed(name != "sphere"));
        settings.push(color());
        word(ItemClass::Body, name, text, settings)
    };
    let mut tube = vec![
        mass(),
        must("inner", one(LENGTH), "Its inner radius."),
        must("outer", one(LENGTH), "Its outer radius."),
        must("height", one(LENGTH), "Its length along z."),
    ];
    tube.extend(placed(true));
    tube.push(color());
    vec![
        word(
            ItemClass::Body,
            "point",
            "A mass at one point.",
            vec![mass(), placed(false).remove(0)],
        ),
        solid("sphere", "A solid ball."),
        solid("block", "A solid block."),
        solid("cylinder", "A solid cylinder along z."),
        solid("capsule", "A solid cylinder along z with half balls on its ends."),
        word(ItemClass::Body, "tube", "A tube along z.", tube),
        mesh(),
        beam(),
        word(
            ItemClass::Body,
            "general",
            "A body with given inertia.",
            vec![
                mass(),
                must(
                    "inertia",
                    three(&["kg*m^2"]),
                    "Moments of inertia about the axes x, y and z through its centre of mass.",
                ),
                may("center", three(LENGTH), "Its centre of mass; the origin if left out."),
                may(
                    "products",
                    three(&["kg*m^2"]),
                    "The entries xy, yz and zx of the matrix of inertia; zero if left out.",
                ),
            ],
        ),
        word(
            ItemClass::Body,
            "copy",
            "A body with the mass and the shape of another one, for parts that are used several \
             times.",
            vec![must("body", Wants::Body, "The body that it is like, which is no copy itself.")],
        ),
        word(
            ItemClass::Body,
            "massless",
            "A body without mass, for a joint made of several.",
            Vec::new(),
        ),
        knot(),
        word(
            ItemClass::Body,
            "world",
            "What does not move. Only `ground` is of this kind, and it exists by itself.",
            vec![may(
                "gravity",
                three(&["m/s^2"]),
                "The acceleration of free fall; 9.80665 m/s^2 against z if left out.",
            )],
        ),
    ]
}

fn knot() -> Word {
    word(
        ItemClass::Body,
        "knot",
        "A place where mooring lines meet, a weight or a float: a body that moves freely without \
         turning. It needs no joint, and lies on the seabed of the first line that ends at it; its \
         place is recorded as the positions `q1`, `q2` and `q3` of \
         `<name>_joint`.",
        vec![
            must("mass", one(MASS), "Its mass."),
            may("volume", one(&["m^3"]), "The water that it displaces, which lifts it."),
            may("area", one(&["m^2"]), "Its area times its coefficient of drag."),
            may("density", one(&["kg/m^3"]), "The density of the water; 1025 kg/m^3 if left out."),
            may(
                "start",
                three(LENGTH),
                "Where it starts. If left out, where all lines are at rest while the other bodies \
                 are held.",
            ),
        ],
    )
}

/// The two bodies of a joint and where it is on them.
fn pair(axis: &[(&str, &str)]) -> Vec<Setting> {
    let mut list = vec![
        must("parent", Wants::Body, "The body that is nearer to the ground."),
        must("child", Wants::Body, "The body that it carries."),
    ];
    list.extend(axis.iter().map(|(name, text)| must(name, three(NUMBER), text)));
    list
}

fn seats() -> Vec<Setting> {
    vec![
        may("on_parent", three(LENGTH), "Where the joint is on the parent."),
        may("on_child", three(LENGTH), "Where the joint is on the child."),
        may("turn_parent", three(ANGLE), &angles("the joint on the parent")),
        may("turn_child", three(ANGLE), &angles("the joint on the child")),
    ]
}

/// Units of what belongs to a turn or a shift.
struct Units {
    place: &'static str,
    places: &'static [&'static str],
    speed: &'static [&'static str],
    stiffness: &'static [&'static str],
    damping: &'static [&'static str],
    effort: &'static [&'static str],
    braking: &'static [&'static str],
}

const TURNING: Units = Units {
    place: "rad",
    places: ANGLE,
    speed: &["rad/s"],
    stiffness: &["N*m/rad"],
    damping: &["N*m*s/rad"],
    effort: &["N*m"],
    braking: &["s/rad"],
};

const SHIFTING: Units = Units {
    place: "m",
    places: LENGTH,
    speed: &["m/s"],
    stiffness: &["N/m"],
    damping: &["N*s/m"],
    effort: &["N"],
    braking: &["s/m"],
};

/// What can be said about one motion. Of several motions, each has its number
/// after the names.
fn motion(number: &str, units: &Units) -> Vec<Setting> {
    let of = |name: &str| format!("{name}{number}");
    let own = if number.is_empty() { String::new() } else { format!(" of motion {number}") };
    let list = [
        ("start", units.places, "Where it starts, as near as loops permit"),
        ("speed", units.speed, "The speed at the start"),
        ("stiffness", units.stiffness, "The stiffness of a spring"),
        ("rest", units.places, "Where the spring is relaxed"),
        ("damping", units.damping, "Viscous damping"),
        ("friction", units.effort, "Dry friction"),
        ("lower", units.places, "The lower end of its range"),
        ("upper", units.places, "The upper end of its range"),
        ("stop_stiffness", units.stiffness, "The stiffness of the stops at the ends"),
        ("stop_braking", units.braking, "How much the stops brake"),
    ];
    let mut found: Vec<Setting> = list
        .into_iter()
        .map(|(name, unit, text)| may(&of(name), one(unit), &format!("{text}{own}.")))
        .collect();
    let text = format!("The motion{own} that a drive enforces, which may depend on time.");
    found.push(may(&of("follow"), Wants::Motion(units.place), &text));
    found
}

fn exact() -> Setting {
    may(
        "exact",
        Wants::Truth,
        "Whether loops must close with exactly this start, which is zero if left out.",
    )
}

const AXIS: (&str, &str) = ("axis", "The direction of its axis.");
const AXES: [(&str, &str); 2] = [
    ("axis", "The direction of the axis that is fixed in the parent."),
    ("second", "The direction of the axis that is fixed in the child."),
];
const NORMAL: (&str, &str) = ("normal", "The direction at right angles to the plane.");

/// Name, meaning, axes with their meanings, and settings of the motions.
type Plain = (&'static str, &'static str, Vec<(&'static str, &'static str)>, Vec<Setting>);

/// Kinds of joints that can also close loops, with their axes and motions.
fn plain() -> Vec<Plain> {
    let several = |motions: &[&Units]| {
        let list = motions.iter().enumerate();
        list.flat_map(|(k, units)| motion(&(k + 1).to_string(), units)).collect()
    };
    vec![
        ("fixed", "No motion at all.", vec![], vec![]),
        ("revolute", "A hinge.", vec![AXIS], motion("", &TURNING)),
        ("prismatic", "A slide.", vec![AXIS], motion("", &SHIFTING)),
        (
            "cylindrical",
            "A sleeve that slides along an axis, motion 1, and turns about it, motion 2.",
            vec![AXIS],
            several(&[&SHIFTING, &TURNING]),
        ),
        (
            "universal",
            "Two hinges in one point, as in a cardan shaft.",
            AXES.to_vec(),
            several(&[&TURNING, &TURNING]),
        ),
        (
            "planar",
            "Slides on a plane, motions 1 and 2, and turns about its normal, motion 3.",
            vec![NORMAL],
            several(&[&SHIFTING, &SHIFTING, &TURNING]),
        ),
        (
            "spherical",
            "A ball in a socket.",
            vec![],
            vec![
                may("start", three(ANGLE), &angles("the child at the start")),
                may("speed", three(&["rad/s"]), "The angular velocity at the start."),
                may("stiffness", one(TURNING.stiffness), "The stiffness of a spring."),
                may("damping", one(TURNING.damping), "Viscous damping."),
                may("friction", one(TURNING.effort), "Dry friction."),
                may("upper", one(ANGLE), "The largest angle between the axes z of both sides."),
                may("stop_stiffness", one(TURNING.stiffness), "The stiffness of the stop."),
                may("stop_braking", one(TURNING.braking), "How much the stop brakes."),
            ],
        ),
    ]
}

fn joints() -> Vec<Word> {
    let mut found: Vec<Word> = plain()
        .into_iter()
        .map(|(name, text, axes, motions)| {
            let mut settings = pair(&axes);
            settings.extend(seats());
            if !motions.is_empty() {
                settings.push(exact());
            }
            settings.extend(motions);
            word(ItemClass::Joint, name, text, settings)
        })
        .collect();
    let mut free = pair(&[]);
    free.extend(seats());
    free.extend([
        exact(),
        may("start", three(LENGTH), "The place of the child at the start."),
        may("start_turn", three(ANGLE), &angles("the child at the start")),
        may("speed", three(&["m/s"]), "The velocity at the start."),
        may("spin", three(&["rad/s"]), "The angular velocity at the start."),
    ]);
    found.push(word(ItemClass::Joint, "free", "No connection: the child moves freely.", free));
    let mut screw = pair(&[AXIS]);
    let text = "How far the child moves in one turn; above zero for a right-handed thread.";
    screw.push(must("lead", one(LENGTH), text));
    screw.extend(seats());
    screw.push(exact());
    screw.extend(motion("1", &SHIFTING));
    screw.extend(motion("2", &TURNING));
    let text = "A thread: the child turns about an axis, motion 2, and moves along it, motion 1.";
    found.push(word(ItemClass::Joint, "screw", text, screw));
    let mut curve = pair(&[]);
    curve.extend(track());
    curve.extend(seats());
    curve.push(exact());
    curve.extend(motion("", &SHIFTING));
    let text = "A bead on a wire: the child follows a smooth curve on the parent without turning.";
    found.push(word(ItemClass::Joint, "curve", text, curve));
    found
}

fn track() -> [Setting; 2] {
    let points = "Points through which the curve goes, one in each row.";
    [
        must("points", Wants::Numbers(LENGTH, Count::Rows(3)), points),
        may("closed", Wants::Truth, "Whether the curve returns to its first point."),
    ]
}

/// Two points on two bodies.
fn ends() -> [Setting; 2] {
    [
        may("on_first", three(LENGTH), "The point on the first body."),
        may("on_second", three(LENGTH), "The point on the second body."),
    ]
}

fn two() -> Vec<Setting> {
    vec![must("first", Wants::Body, "A body."), must("second", Wants::Body, "Another body.")]
}

fn constraints() -> Vec<Word> {
    let mut found: Vec<Word> = plain()
        .into_iter()
        .map(|(name, text, axes, _)| {
            let mut settings = pair(&axes);
            settings.extend(seats());
            word(ItemClass::Constraint, name, &format!("{text} It closes a loop."), settings)
        })
        .collect();
    let mut rod = two();
    rod.push(must("length", one(LENGTH), "Its length."));
    rod.extend(ends());
    let text = "Keeps the distance of two points, like a light rod with a ball at each end.";
    found.push(word(ItemClass::Constraint, "rod", text, rod));
    let joint = |name: &str, text: &str| must(name, Wants::Joint, text);
    let gear = vec![
        joint("joint", "The joint that follows."),
        joint("by", "The joint that it follows."),
        must("ratio", one(NUMBER), "How far the first one moves for each unit of the second."),
        may("offset", one(&["rad", "m"]), "The position of the first one when the second is zero."),
    ];
    let text = "Makes a joint follow another one of the same kind, like gears.";
    found.push(word(ItemClass::Constraint, "gear", text, gear));
    let rack = vec![
        joint("slide", "The prismatic joint of the rack."),
        joint("pinion", "The revolute joint of the pinion."),
        must("radius", one(LENGTH), "The radius of the pinion; below zero on the other side."),
        may("offset", one(LENGTH), "The position of the rack when the angle is zero."),
    ];
    found.push(word(ItemClass::Constraint, "rack", "A rack that a pinion moves.", rack));
    let belt = vec![
        joint("driven", "The joint of the driven pulley."),
        joint("driver", "The joint of the pulley that drives it."),
        must("driven_radius", one(LENGTH), "The radius of the driven pulley."),
        must("driver_radius", one(LENGTH), "The radius of the pulley that drives it."),
        may("crossed", Wants::Truth, "Whether it is crossed, so that they turn in opposite ways."),
    ];
    let text = "A belt around two pulleys whose axes keep their distance.";
    found.push(word(ItemClass::Constraint, "belt", text, belt));
    found.push(cable());
    let mut follow = vec![
        must("track", Wants::Body, "The body that has the curve."),
        must("body", Wants::Body, "The body with the point."),
    ];
    follow.extend(track());
    follow.push(may("at", three(LENGTH), "The point on the body."));
    let text = "The distance along the curve at which it starts, as near as loops permit.";
    follow.push(may("start", one(LENGTH), text));
    let text = "Keeps a point of a body on a smooth curve, while the body turns freely.";
    found.push(word(ItemClass::Constraint, "on_curve", text, follow));
    found
}

fn cable() -> Word {
    let settings = vec![
        must("bodies", Wants::Bodies, "The bodies that it touches, from one end to the other."),
        must(
            "points",
            Wants::Numbers(LENGTH, Count::Rows(3)),
            "For each of them one row: an end, a ring or the centre of a pulley.",
        ),
        may(
            "radii",
            Wants::Numbers(LENGTH, Count::Any),
            "The radii of the pulleys, above zero where it runs anticlockwise about the normal, \
             and zero for ends and rings.",
        ),
        may("normal", three(NUMBER), "The direction at right angles to the pulleys."),
        may("length", one(LENGTH), "Its length; as long as the start needs it if left out."),
        may("wound_on", Wants::Joints, "Joints of drums on which its ends are wound."),
        may(
            "drum_radii",
            Wants::Numbers(LENGTH, Count::Any),
            "The radii of the drums, above zero if turning them forwards shortens it.",
        ),
    ];
    word(ItemClass::Constraint, "cable", "A taut cable that runs over pulleys.", settings)
}

fn others() -> Vec<Word> {
    let mut touch = two();
    let shape = "Its shape; that of the body itself if left out, and a plane for the ground.";
    touch.extend([
        may("first_shape", Wants::Shape, shape),
        may("second_shape", Wants::Shape, shape),
        may("stiffness", one(SHIFTING.stiffness), "How stiff the bodies are; 1e6 N/m if left out."),
        may("braking", one(SHIFTING.braking), "How much an impact is braked; 100 s/m if left out."),
        may("friction", one(NUMBER), "The coefficient of friction; 0.8 if left out."),
        may("static_friction", one(NUMBER), "The coefficient for bodies that stick."),
        may("creep", one(SHIFTING.speed), "The speed that separates sticking from sliding."),
    ]);
    let mut line = two();
    line.extend(ends());
    let body = || must("body", Wants::Body, "The body.");
    let at = || may("at", three(LENGTH), "The point on the body.");
    let motion = may("motion", one(NUMBER), "The number of its motion, if it has several.");
    let joint = must("joint", Wants::Joint, "The joint.");
    vec![
        word(ItemClass::Contact, "touch", "Two bodies that can touch each other.", touch),
        word(
            ItemClass::Port,
            "joint",
            "Acts on the child of a joint and in the opposite way on its parent.",
            vec![joint.clone(), motion],
        ),
        word(
            ItemClass::Port,
            "spin",
            "A torque from the ground on a body, about an axis of the body.",
            vec![
                body(),
                must("axis", three(NUMBER), "The axis, which turns with the body."),
                may("at", three(LENGTH), "Where it acts on a beam; elsewhere this is the same."),
            ],
        ),
        word(
            ItemClass::Port,
            "push",
            "A force from the ground on a point of a body.",
            vec![
                body(),
                must("direction", three(NUMBER), "Its direction, which does not turn."),
                at(),
            ],
        ),
        word(ItemClass::Port, "line", "Acts between two points, like a hydraulic cylinder.", line),
        word(
            ItemClass::Sensor,
            "point",
            "Records the place `x`, `y`, `z` and the velocity `vx`, `vy`, `vz` of a point.",
            vec![
                body(),
                at(),
                may("acceleration", Wants::Truth, "Whether to record `ax`, `ay` and `az` too."),
            ],
        ),
        word(
            ItemClass::Sensor,
            "force",
            "Records the force `fx`, `fy`, `fz` and the torque `tx`, `ty`, `tz` that the parent \
             of a joint exerts on the child.",
            vec![joint],
        ),
    ]
}

/// Where the matrices of water belong on several bodies.
fn afloat() -> [Setting; 2] {
    let rows = |unit| Wants::Numbers(unit, Count::Rows(3));
    [
        may(
            "at",
            rows(LENGTH),
            "For each body a row: the point about which moments are taken; its origin if left out.",
        ),
        may(
            "turn",
            rows(ANGLE),
            "For each body a row: turns of the axes of the matrices on it about the fixed axes x, \
             y and z, one after the other: roll, pitch, yaw.",
        ),
    ]
}

/// What water does to bodies.
#[expect(clippy::too_many_lines, reason = "it is a list")]
fn waters() -> Vec<Word> {
    const STIFFNESS: &[&str] = &["N/m"];
    let table =
        |name: &str, unit, text: &str| may(name, Wants::Numbers(unit, Count::Rows(3)), text);
    let bodies = || must("bodies", Wants::Bodies, "A body, or several as in `[float spar]`.");
    let symmetric = || {
        may(
            "symmetric",
            Wants::Truth,
            "Whether to take the mean of both sides of the diagonal; if not, a matrix that is not \
             symmetric is a mistake.",
        )
    };
    let mut mass = vec![
        bodies(),
        table("mass", MASS, "The force for an acceleration."),
        table(
            "coupling",
            &["kg*m"],
            "The force for an angular acceleration. The moment for an \
             acceleration follows from it.",
        ),
        table("inertia", &["kg*m^2"], "The moment for an angular acceleration."),
    ];
    mass.extend(afloat());
    mass.push(symmetric());
    let buoyancy = vec![
        must("body", Wants::Body, "The body."),
        table("stiffness", STIFFNESS, "The force for a shift."),
        table(
            "coupling",
            &["N/rad"],
            "The force for a turn. The moment for a shift follows from it.",
        ),
        table("turning", TURNING.stiffness, "The moment for a turn."),
        may("lift", one(SHIFTING.effort), "The force upwards at rest; zero if left out."),
        may(
            "at",
            three(LENGTH),
            "The point on the body for which this holds; its origin if left out.",
        ),
        may("turn", three(ANGLE), &angles("the axes of the matrices on the body")),
        may("rest", three(LENGTH), "Where that point is at rest, seen from the ground."),
        may("rest_turn", three(ANGLE), &(angles("these axes at rest") + " Axis z points upwards.")),
        may(
            "size",
            one(LENGTH),
            "How large the body is. A run warns when it moves by more than a fifth of this. The \
             smallest extent of its shape if left out.",
        ),
        symmetric(),
    ];
    let mut memory = vec![
        bodies(),
        may(
            "rates",
            Wants::Numbers(&["1/s"], Count::Any),
            "How the states change each other: the rows of a square matrix, one after the other in \
             a single row. Without states only the last four matrices act.",
        ),
        table(
            "from_v",
            STIFFNESS,
            "How velocities change the states: for each body one row for \
             each state.",
        ),
        table("from_w", &["N/rad"], "How angular velocities change them, in the same order."),
        table("force", NUMBER, "The force for each state, in the same order."),
        table("moment", LENGTH, "The moment for each state, in the same order."),
        table("force_v", SHIFTING.damping, "The force for a velocity at the same moment."),
        table("force_w", &["N*s/rad"], "The force for an angular velocity."),
        table("moment_v", &["N*s"], "The moment for a velocity."),
        table("moment_w", TURNING.damping, "The moment for an angular velocity."),
    ];
    memory.extend(afloat());
    vec![
        word(
            ItemClass::Contact,
            "added_mass",
            "The water that bodies have to accelerate, as three rows of three numbers. For several \
             bodies there are three rows for each pair, first the force on the first body by the \
             motions of the first, the second and so on, then that on the second. The matrices turn \
             with the bodies, and what is left out is zero.",
            mass,
        ),
        word(
            ItemClass::Contact,
            "buoyancy",
            "The forces on a floating body near its position of rest, against its motion from \
             there. Shifts are along the axes of rest, and tilts are those that the body sees. What \
             is left out is zero.",
            buoyancy,
        ),
        word(
            ItemClass::Contact,
            "memory",
            "The forces of water that earlier motions still move, against the motion. With states \
             `x` in N and the velocities `v` and `w` of each body, `x` changes by \
             `rates*x + from_v*v + from_w*w`, the force is `force*x + force_v*v + force_w*w` and \
             the moment `moment*x + moment_v*v + moment_w*w`. The axes stay level when the body \
             tilts. They turn with its heading, but keep that of rest if `waves` push one of the \
             bodies. The four last matrices have three rows for each pair of bodies, as those of \
             `added_mass`.",
            memory,
        ),
    ]
}

/// What holds floating bodies.
#[expect(clippy::too_many_lines, reason = "it is a list")]
fn moorings() -> Vec<Word> {
    let each = |unit| Wants::Numbers(unit, Count::Any);
    let table =
        |name: &str, unit, text: &str| may(name, Wants::Numbers(unit, Count::Rows(3)), text);
    let mooring = vec![
        must("body", Wants::Body, "The body."),
        table("stiffness", SHIFTING.stiffness, "The force for a shift."),
        table(
            "coupling",
            &["N/rad"],
            "The force for a turn. The moment for a shift follows from it.",
        ),
        table("turning", TURNING.stiffness, "The moment for a turn."),
        may("force", three(SHIFTING.effort), "The force on the body at rest."),
        may("moment", three(TURNING.effort), "The moment on the body at rest."),
        table("force_v", SHIFTING.damping, "The force for a velocity."),
        table("force_w", &["N*s/rad"], "The force for an angular velocity."),
        table("moment_v", &["N*s"], "The moment for a velocity."),
        table("moment_w", TURNING.damping, "The moment for an angular velocity."),
        may("at", three(LENGTH), "The point on the body for which this holds."),
        may("turn", three(ANGLE), &angles("the axes of rest on the body")),
        may("rest", three(LENGTH), "Where that point is at rest, seen from the ground."),
        may(
            "rest_turn",
            three(ANGLE),
            &(angles("these axes at rest") + " All numbers are along them."),
        ),
        may(
            "symmetric",
            Wants::Truth,
            "Whether to take the mean of both sides of the diagonal of the stiffness; if not, one \
             that is not symmetric is a mistake.",
        ),
    ];
    let over = vec![
        must("body", Wants::Body, "The body."),
        must("anchor", three(LENGTH), "Where the anchor is on the ground."),
        must("distances", each(LENGTH), "Level distances from the anchor, rising."),
        must(
            "level",
            each(SHIFTING.effort),
            "The force towards the anchor at each distance. With `heights`, the values for the \
             first height, then those for the second one, and so on, in a single row.",
        ),
        may("heights", each(LENGTH), "Heights above the anchor, rising."),
        may(
            "down",
            each(SHIFTING.effort),
            "The force downwards, in the same order. It needs `heights`.",
        ),
        may("at", three(LENGTH), "Where the line is on the body; its origin if left out."),
    ];
    let several = " One number for the whole line, or one for each section.";
    let sides = Wants::Numbers(NUMBER, Count::Rows(2));
    let mut line = vec![
        must("first", Wants::Body, "Where it begins: a body, a `knot`, or `ground` for an anchor."),
        must("second", Wants::Body, "Where it ends."),
        must("length", each(LENGTH), "Its length without tension, or that of each section."),
        must(
            "mass",
            each(&["kg/m"]),
            &format!("The mass of a metre outside of the water.{several}"),
        ),
        must(
            "diameter",
            each(LENGTH),
            &format!("The diameter of a round rope with the same volume.{several}"),
        ),
        must(
            "stiffness",
            each(SHIFTING.effort),
            &format!(
                "The tension that would double its length: Young's modulus times area.{several}"
            ),
        ),
    ];
    line.extend(ends());
    line.extend([
        may(
            "damping",
            each(&["N*s"]),
            &format!(
                "The tension for a stretching of one per second. If left out, 80 % of that at which \
                 a piece just does not swing by itself.{several}"
            ),
        ),
        may(
            "drag",
            sides.clone(),
            "The coefficients of drag along the line, for its skin, and across it, for its \
             diameter: one row, or one for each section; `[0.01 1.2]` if left out.",
        ),
        may(
            "added",
            sides,
            "The coefficients of added mass along the line and across it, in the same way; `[0 1]` \
             if left out.",
        ),
        may(
            "pieces",
            each(NUMBER),
            "Into how many pieces it is divided, or each of its sections; 20 for all if left out.",
        ),
        may(
            "weights",
            each(MASS),
            "The masses that hang where a section ends and the next one begins.",
        ),
        may("volumes", each(&["m^3"]), "Their volumes. With much volume they are floats."),
        may("areas", each(&["m^2"]), "Their areas times their coefficients of drag."),
        may("density", one(&["kg/m^3"]), "The density of the water; 1025 kg/m^3 if left out."),
        may("depth", one(LENGTH), "How deep the seabed is; that of `waves` if left out."),
        may(
            "ground_stiffness",
            one(&["N/m^3"]),
            "The pressure of the seabed for each metre that the line sinks in; 3e5 N/m^3 if left \
             out.",
        ),
        may("ground_braking", one(&["s/m"]), "How much the seabed brakes; 10 s/m if left out."),
        may("friction", one(NUMBER), "The coefficient of friction on the seabed; zero if left out."),
        may(
            "calm",
            Wants::Truth,
            "Whether to leave out the motion of the water in the waves, which saves much time in a \
             sea of many waves. The current stays.",
        ),
        may(
            "energy",
            Wants::Truth,
            "Whether to record `energy` and `power`, which can double the time of a run. The \
             account of energy of the mechanism has both in any case.",
        ),
    ]);
    vec![
        word(
            ItemClass::Contact,
            "mooring",
            "Holds a body near a position of rest, by matrices with three rows each. All forces are \
             along the axes of rest and against the motion, and come on top of `force` and \
             `moment`. A turn counts as the sine of its angle times its axis. What is left out is \
             zero.",
            mooring,
        ),
        word(
            ItemClass::Contact,
            "mooring_table",
            "Holds a body with a line whose force follows from the distance to its anchor. Between \
             the points of the table the force is smooth and gives back all that it takes. The \
             line has no mass and no drag.",
            over,
        ),
        word(
            ItemClass::Contact,
            "mooring_line",
            "A chain, a rope or a wire that moves by itself in the water: masses joined by elastic \
             pieces, with weight, lift, drag, the water that they take along, and the seabed. It \
             starts at rest. The surface of the water is at z = 0.",
            line,
        ),
    ]
}

/// What waves, currents and drag do to bodies.
#[expect(clippy::too_many_lines, reason = "it is a list")]
fn seas() -> Vec<Word> {
    let each = |unit| Wants::Numbers(unit, Count::Any);
    let table =
        |name: &str, unit, text: &str| may(name, Wants::Numbers(unit, Count::Rows(3)), text);
    let [at, turn] = ["at", "turn"].map(|name| {
        let (unit, text) = if name == "at" {
            (LENGTH, "The point on the body about which this holds; its origin if left out.".into())
        } else {
            (ANGLE, angles("the axes of the matrices on the body"))
        };
        may(name, three(unit), &text)
    });
    let waves = vec![
        may("bodies", Wants::Bodies, "The bodies that the waves push, as in `[float spar]`."),
        may("frequencies", each(&["rad/s"]), "The angular frequency of each wave."),
        may("amplitudes", each(LENGTH), "Half the height of each wave from trough to crest."),
        may("phases", each(ANGLE), "The angle of each wave at the origin at the time zero."),
        may(
            "directions",
            each(ANGLE),
            "Where each wave goes, from x towards y, or one number for all; along x if left out.",
        ),
        may("depth", one(LENGTH), "How deep the water is; very deep if left out."),
        may("soft_start", one(&["s"]), "The time in which the waves grow from nothing."),
        table("force", SHIFTING.effort, "The largest force: for each body one row for each wave."),
        table("force_phase", ANGLE, "Its angles at the time zero, in the same order."),
        table("moment", TURNING.effort, "The largest moment, in the same order."),
        table("moment_phase", ANGLE, "Its angles, in the same order."),
        may(
            "at",
            Wants::Numbers(LENGTH, Count::Rows(3)),
            "For each body a row: the point at which the forces act; its origin if left out.",
        ),
        may("current", three(&["m/s"]), "The velocity of a steady current at the surface."),
        may("current_depth", one(LENGTH), "Below this depth there is no current."),
        may(
            "current_power",
            one(NUMBER),
            "At the height z, the current has the part `(1 + z/current_depth)^current_power`; 1 \
             if left out.",
        ),
    ];
    let drag = vec![
        must("body", Wants::Body, "The body."),
        table("force_v", SHIFTING.damping, "The force for a velocity."),
        table("force_w", &["N*s/rad"], "The force for an angular velocity."),
        table("moment_v", &["N*s"], "The moment for a velocity."),
        table("moment_w", TURNING.damping, "The moment for an angular velocity."),
        table("force_vv", &["N*s^2/m^2"], "The force for the square of a velocity."),
        table("force_ww", &["N*s^2/rad^2"], "The force for the square of an angular velocity."),
        table("moment_vv", &["N*s^2/m"], "The moment for the square of a velocity."),
        table("moment_ww", &["N*m*s^2/rad^2"], "The moment for that of an angular velocity."),
        at.clone(),
        turn,
    ];
    let pressure = vec![
        must("body", Wants::Body, "The body."),
        must("density", one(&["kg/m^3"]), "The density of the water."),
        may(
            "shape",
            Wants::Shape,
            "Its closed surface. That of the body itself if left out. A `mesh` counts as it is, \
             with its hollows.",
        ),
        may(
            "panels",
            one(NUMBER),
            "The largest number of flat triangles that stand for the surface; 200 if left out. \
             More are more exact and take more time.",
        ),
        may(
            "scattered",
            Wants::Truth,
            "Whether the forces of `waves` on this body are those of the scattered waves alone. If \
             not, the part of the undisturbed waves is taken off them.",
        ),
    ];
    let two = |unit| Wants::Numbers(unit, Count::Exactly(2));
    let morison = vec![
        must("body", Wants::Body, "The body."),
        must("axis", three(NUMBER), "The direction of the piece on the body."),
        may(
            "drag",
            two(&["kg/m"]),
            "Along the axis and across it: half the density times the coefficient of drag times \
             the area.",
        ),
        may(
            "displaced",
            one(MASS),
            "The mass of the water that the piece displaces. It counts for the waves only; the lift of \
             water at rest belongs into `buoyancy`.",
        ),
        may(
            "added",
            two(MASS),
            "Along the axis and across it: the mass of water that the piece takes along, which is \
             the coefficient of added mass times `displaced`.",
        ),
        at,
    ];
    vec![
        word(
            ItemClass::Contact,
            "waves",
            "The sea of a mechanism, a sum of waves, with the forces that it has on floating \
             bodies and with a current. The surface at rest is at z = 0. Forces and moments are \
             along x, y and z of the ground and are recorded as `fx` to `tz` behind the name of \
             each body.",
            waves,
        ),
        word(
            ItemClass::Contact,
            "drag",
            "The force against the speed of a body in the water, less that of the current: \
             `force_v*v + force_w*w + force_vv*(v.*abs(v)) + force_ww*(w.*abs(w))`, and the moment \
             in the same way. Each matrix has three rows, along axes on the body, and is zero if \
             left out.",
            drag,
        ),
        word(
            ItemClass::Contact,
            "morison",
            "The force on a short piece of a slender body, from the speed and the acceleration that \
             the waves and the current have where it rests.",
            morison,
        ),
        word(
            ItemClass::Contact,
            "pressure",
            "The pressure of the undisturbed sea on the real surface of a body, up to the surface \
             of the waves: its buoyancy and the force of Froude and Krylov, also for large \
             motions. The surface at rest is at z = 0. A `buoyancy` of the same body may then only \
             say where the body rests, and how large it is.",
            pressure,
        ),
    ]
}

fn shapes() -> Vec<Word> {
    let solid = |name: &str, text: &str| {
        let mut settings = shape(name);
        settings.extend(placed(name != "sphere"));
        word(ItemClass::Shape, name, text, settings)
    };
    let corners = "Points that include all corners, one in each row.";
    vec![
        solid("plane", "Everything below the plane through a point whose normal is z."),
        solid("sphere", "A ball."),
        solid("block", "A block."),
        solid("cylinder", "A cylinder along z."),
        solid("capsule", "A cylinder along z with half balls on its ends."),
        word(
            ItemClass::Shape,
            "hull",
            "The convex hull of points.",
            vec![must("points", Wants::Numbers(LENGTH, Count::Rows(3)), corners)],
        ),
        word(
            ItemClass::Shape,
            "mesh",
            "The convex hull of the triangles in a file, with at most 32 corners.",
            file().into_iter().chain(placed(true)).collect(),
        ),
    ]
}

const AXES_NAMED: [&str; 3] = ["x", "y", "z"];

/// What a kind of item computes.
#[expect(clippy::too_many_lines, reason = "it is a list")]
fn results(class: ItemClass, name: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut add = |name: &str, text: &str| found.push((name.to_owned(), text.to_owned()));
    let along = |add: &mut dyn FnMut(&str, &str), letter: &str, text: &str| {
        for axis in AXES_NAMED {
            add(&format!("{letter}{axis}"), &format!("{text} {axis}"));
        }
    };
    let (force, torque) = ("Force along", "Torque about");
    match (class, name) {
        (ItemClass::Joint, "spherical" | "free") => {
            if name == "free" {
                for (k, axis) in AXES_NAMED.into_iter().enumerate() {
                    add(&format!("q{}", k + 1), &format!("Place along {axis}"));
                    add(&format!("v{}", k + 1), &format!("Velocity along {axis}"));
                }
            }
            for k in 0..4 {
                add(&format!("Q{k}"), "A part of the quaternion, the scalar first");
            }
            along(&mut add, "w", "Angular velocity, as the child sees it, about");
        }
        (ItemClass::Joint, _) => {
            let motions: &[bool] = match name {
                "fixed" => &[],
                "revolute" => &[true],
                "prismatic" | "curve" => &[false],
                "universal" => &[true, true],
                "planar" => &[false, false, true],
                _ => &[false, true],
            };
            for (k, turns) in motions.iter().enumerate() {
                let number = if motions.len() == 1 { String::new() } else { (k + 1).to_string() };
                let (letter, place, speed) = if *turns {
                    ("w", "Angle", "Angular velocity")
                } else {
                    ("v", "Position", "Velocity")
                };
                add(&format!("q{number}"), place);
                add(&format!("{letter}{number}"), speed);
                add(&format!("effort{number}"), "What a given motion takes");
            }
        }
        (ItemClass::Constraint, "rod") => add("fx", "Force in the rod"),
        (ItemClass::Constraint, "gear" | "rack" | "belt") => {
            add("load", "Effort on the first joint");
        }
        (ItemClass::Constraint, "cable") => add("tension", "Tension of the cable"),
        (ItemClass::Constraint, "on_curve") => {
            add("q", "Position on the curve");
            add("v", "Speed on the curve");
        }
        (ItemClass::Constraint, _) | (ItemClass::Sensor, "force") => {
            along(&mut add, "f", force);
            along(&mut add, "t", torque);
        }
        (ItemClass::Sensor, _) => {
            along(&mut add, "", "Place along");
            along(&mut add, "v", "Velocity along");
            along(&mut add, "a", "Acceleration along");
        }
        (ItemClass::Contact, "buoyancy") => add("energy", "What it stores, zero at rest"),
        (ItemClass::Contact, "memory") => {
            add("x1", "Its first state; the others follow as `x2` and so on");
            add("power", "What it takes from the bodies");
        }
        (ItemClass::Contact, "waves") => {
            add("surface", "Height of the waves at the origin");
            add("power", "What the waves give to the bodies");
        }
        (ItemClass::Contact, "drag") => add("power", "What it takes from the body"),
        (ItemClass::Contact, "morison" | "pressure") => {
            along(&mut add, "f", force);
            add("power", "What it takes from the body");
        }
        (ItemClass::Contact, "mooring") => {
            add("energy", "What it stores");
            add("power", "What its damping takes from the body");
        }
        (ItemClass::Contact, "mooring_table") => {
            add("energy", "What it stores");
            add("power", "Always zero, as it has no damping");
        }
        (ItemClass::Contact, "mooring_line") => {
            for axis in AXES_NAMED {
                let text = format!(
                    "Place of its first point behind the first end along {axis}; the others \
                     follow as `{axis}2` and so on"
                );
                add(&format!("{axis}1"), &text);
            }
            add("tension1", "Size of the force at its first end");
            add("tension2", "Size of the force at its second end");
            add(
                "energy",
                "What it stores in its motion, its stretching and its height, with `energy = true`",
            );
            add("power", "What it loses, less what the water gives to it, with `energy = true`");
        }
        (ItemClass::Contact, "touch") => {
            add("gap", "Distance, below zero where the shapes overlap");
            add("push", "Normal force");
            along(&mut add, "rub_", "Friction along");
        }
        (ItemClass::Port, _) => {
            add("t", "Torque of a port that turns");
            add("w", "Angular velocity of a port that turns");
            add("f", "Force of a port that moves along a line");
            add("v", "Velocity of a port that moves along a line");
        }
        (ItemClass::Body | ItemClass::Shape | ItemClass::Contact, _) => {}
    }
    found
}
