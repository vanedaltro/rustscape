//! Mechanisms and files that nobody would write on purpose. Every function
//! answers or says what is wrong; none panics.

use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_ir::Library;
use rustscape_multibody::{
    Assembled, Beam, BodyId, Contact, Domains, Frame, Import, Joint, JointId, Law, Limits,
    MassProperties, Material, Mechanism, Profile, Robot, Shape, State, Target,
};
use rustscape_solve::{Settings, Simulator, Start};

/// Numbers from a generator of the kind xorshift.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(sides).unwrap()).unwrap()
    }

    /// Mostly a usual number, sometimes one from the edge.
    fn number(&mut self) -> f64 {
        const USUAL: [f64; 8] = [0.0, 1.0, -1.0, 0.5, 0.1, 2.0, -0.3, 3.0];
        const EDGE: [f64; 10] = [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1e308,
            -1e308,
            1e-308,
            5e-324,
            1e20,
            1e-20,
            -0.0,
        ];
        if self.roll(150) == 0 { EDGE[self.roll(10)] } else { USUAL[self.roll(8)] }
    }

    fn vector(&mut self) -> [f64; 3] {
        [(); 3].map(|()| self.number())
    }

    fn list(&mut self, count: usize) -> Vec<f64> {
        (0..count).map(|_| self.number()).collect()
    }

    fn frame(&mut self) -> Frame {
        Frame::at(self.vector()).turned(self.vector(), self.number())
    }

    fn mass(&mut self) -> MassProperties {
        let size = self.number();
        match self.roll(60) {
            0 => MassProperties::point(self.number(), self.vector()),
            1 => MassProperties::principal(self.number(), self.vector()),
            2 => MassProperties::tube(self.number(), size, self.number(), self.number()),
            3 => MassProperties::capsule(self.number(), size, self.number()),
            _ => MassProperties::block(1.0, [0.1, 0.2, 0.3]),
        }
        .placed(&self.frame())
    }

    fn shape(&mut self) -> Shape {
        let any = self.roll(50) == 0;
        let mut size = || if any { self.number() } else { self.number().abs().max(0.05) };
        let (radius, height, size) = (size(), size(), [size(), size(), size()]);
        match self.roll(6) {
            0 => Shape::Plane,
            1 => Shape::Sphere { radius },
            2 => Shape::Capsule { radius, height },
            3 => Shape::Block { size },
            4 => Shape::Cylinder { radius, height },
            _ => Shape::Hull { corners: (0..=self.roll(5)).map(|_| self.vector()).collect() },
        }
    }

    fn joint(&mut self) -> Joint {
        let axis = self.vector();
        let kind = self.roll(8);
        let mut joint = match kind {
            0 => Joint::fixed(),
            1 => Joint::prismatic(axis),
            2 => Joint::cylindrical(axis),
            3 => Joint::universal(axis, self.vector()),
            4 => Joint::planar(axis),
            5 => Joint::spherical(),
            6 => Joint::free(),
            _ => Joint::revolute(axis),
        };
        joint = joint.on_parent(self.frame()).on_child(self.frame());
        // Quaternions have one number more than motions.
        let count = joint.degrees_of_freedom();
        let places = count + usize::from(kind == 5 || kind == 6);
        for _ in 0..self.roll(3) {
            let (motion, value) = (self.roll(count.max(1)), self.number().abs());
            joint = match self.roll(6) {
                0 => {
                    let count = if self.roll(10) == 0 { 3 } else { places };
                    joint.starting_at(&self.list(count))
                }
                1 => {
                    let count = if self.roll(10) == 0 { 3 } else { joint.degrees_of_freedom() };
                    joint.moving_at(&self.list(count))
                }
                2 => joint.damped(value),
                3 => joint.sprung(value, self.number()),
                4 => joint.with(motion, Law { damping: value, ..Law::default() }),
                _ => joint.limited(Limits::new(-value, self.number().abs())),
            };
        }
        joint
    }

    fn beam(&mut self) -> Beam {
        let mut size = || if self.roll(8) == 0 { self.number() } else { 0.05 };
        let profile = match size() {
            0.05 => Profile::round(size()),
            _ => Profile::general(size(), [size(), size()], size()),
        };
        let mut material = Material::new(1e7, size(), 1000.0);
        material.damping = Some(size());
        let length = 20.0 * size();
        Beam::new(length, profile, material).divided(self.roll(5))
    }

    fn mechanism(&mut self) -> Mechanism {
        let mut m = Mechanism::new("m");
        if self.roll(10) == 0 {
            m.set_gravity(self.vector());
        }
        let count = 1 + self.roll(4);
        // Handles from elsewhere can name what does not exist.
        let other = &mut Mechanism::new("other");
        let far = (0..6).map(|k| other.body(&format!("b{k}"), self.mass())).next_back().unwrap();
        let (mut bodies, mut joints) = (vec![BodyId::GROUND], Vec::<JointId>::new());
        for k in 0..count {
            let body = m.body(&format!("b{k}"), self.mass());
            let parent = bodies[self.roll(bodies.len())];
            joints.push(m.joint(&format!("j{k}"), parent, body, self.joint()));
            bodies.push(body);
            let shape = self.shape();
            m.show(body, shape.at(self.frame()), [0.5; 4]);
        }
        if self.roll(4) == 0 {
            let beam = m.beam("beam", self.beam());
            let (plate, _) = m.on_beam(beam, self.vector());
            m.joint("held", bodies[self.roll(bodies.len())], plate, self.joint());
            bodies.push(plate);
            bodies.push(m.on_beam(beam, self.vector()).0);
        }
        if self.roll(20) == 0 {
            bodies.push(far);
        }
        for k in 0..self.roll(3) {
            let (a, b) = (bodies[self.roll(bodies.len())], bodies[self.roll(bodies.len())]);
            let geared = [(); 2].map(|()| joints[self.roll(joints.len())]);
            let name = format!("x{k}");
            match self.roll(8) {
                0 => m.close(&name, a, b, self.joint()),
                1 => m.rod(&name, (a, self.vector()), (b, self.vector()), self.number()),
                2 => m.gear(&name, geared[0], geared[1], self.number(), self.number()),
                3 => {
                    let one = self.shape().at(self.frame());
                    m.contact(&name, (a, one), (b, self.shape()), Contact::with_friction(0.5));
                }
                4 => m.port_on(&name, geared[0], self.roll(4)),
                5 => m.push_port(&name, (a, self.vector()), self.vector()),
                6 => m.line_port(&name, (a, self.vector()), (b, self.vector())),
                _ => m.observe(&name, a, self.vector()),
            }
        }
        m
    }
}

/// Takes some steps, if the mechanism can start. Returns whether it did.
fn simulated(own: &Assembled) -> bool {
    let mut library = Library::new();
    let domains = Domains::define(&mut library).unwrap();
    let Ok(component) = own.component(&library, &domains) else { return false };
    let id = library.add(component);
    let model = library.flatten(id).unwrap_or_else(|errors| panic!("{errors:?}"));
    let Ok(model) = compile(&model, &Options::default()) else { return false };
    let mut run = Simulator::new(Arc::new(model), Settings::default()).unwrap();
    run.start(&Start::Targets).is_ok() && (0..20).all(|_| run.step(0.1).is_ok())
}

#[test]
fn no_mechanism_makes_a_function_panic() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let mut kinds = std::collections::BTreeMap::<String, u32>::new();
    let (mut good, mut bad, mut ran) = (0, 0, 0);
    for _ in 0..1500 {
        let m = dice.mechanism();
        let Ok(own) = m.assemble().map_err(|errors| {
            assert_ne!(errors.len(), 0);
            *kinds.entry(errors[0].message.clone()).or_insert(0) += 1;
        }) else {
            bad += 1;
            continue;
        };
        good += 1;
        let start = own.start();
        assert!(start.positions.iter().chain(&start.velocities).all(|x| x.is_finite()));
        let count = start.velocities.len();
        for round in 0..3 {
            let mut state = start.clone();
            if round > 0 {
                state.positions.iter_mut().for_each(|x| *x = dice.number());
            }
            if round > 1 {
                state = {
                    let sizes = [dice.roll(9), dice.roll(9)];
                    let [positions, velocities] = sizes.map(|count| dice.list(count));
                    State { positions, velocities }
                };
            }
            let efforts: Vec<f64> = (0..count).map(|_| dice.number()).collect();
            let _ = own.forward_dynamics(&state, &efforts);
            let _ = own.inverse_dynamics(&state, &efforts);
            let _ = own.reactions(&state, &efforts);
            let _ = (own.poses(&state), own.energy(&state), own.momentum(&state));
            let _ = own.strain_energy(&state);
            let _ = own.loop_gap(&state);
            let body = m.find_body("b0").unwrap();
            let _ = own.velocity(&state, body, dice.vector());
            let target = Target::place(body, dice.vector(), dice.vector());
            let _ = own.inverse_kinematics(&state, &[target]);
            let mut film = own.record();
            let _ = film.add(dice.number(), &state);
            let _ = film.add(dice.number(), &state);
            let _ = film.to_glb();
        }
        if good % 15 == 0 {
            ran += u32::from(simulated(&own));
        }
    }
    // Both ways are taken often, and for many reasons.
    assert!(
        good > 300 && bad > 300 && kinds.len() > 20 && ran > 20,
        "{ran} of {good} good, {kinds:#?}"
    );
}

/// Files with single characters or pieces changed.
#[test]
fn no_file_makes_the_reader_panic() {
    let text = r#"<robot name="r"><material name="m"><color rgba="1 0 0 1"/></material>
<link name="a"/><link name="b"><inertial><origin xyz="0 0 1" rpy="0 1 0"/><mass value="2"/>
<inertia ixx="1" ixy="0" ixz="0" iyy="1" iyz="0" izz="1"/></inertial>
<visual><geometry><box size="1 1 1"/></geometry><material name="m"/></visual>
<collision><geometry><cylinder radius="1" length="2"/></geometry></collision></link>
<link name="c"/><joint name="j" type="revolute"><parent link="a"/><child link="b"/>
<axis xyz="0 1 0"/><limit lower="-1" upper="1" effort="3" velocity="4"/></joint>
<joint name="k" type="prismatic"><parent link="b"/><child link="c"/><mimic joint="j"/>
<dynamics damping="1" friction="2"/><limit effort="1" velocity="1"/></joint></robot>"#;
    let pieces = ["\"", "<", "/>", "-", "1e999", "nan", "", " ", "a", "é", "&#0;", "j", "0"];
    let words: Vec<&str> = text.split_inclusive(['"', ' ', '<']).collect();
    let mut dice = Dice(88_172_645_463_325_252);
    let (mut good, mut bad) = (0, 0);
    let free = Import { floating: true, ground: Some(Contact::default()), ..Import::default() };
    for _ in 0..6000 {
        let mut own: Vec<&str> = words.clone();
        for _ in 0..=dice.roll(2) {
            let (at, from) = (dice.roll(own.len()), dice.roll(words.len()));
            match dice.roll(3) {
                0 => own[at] = pieces[dice.roll(pieces.len())],
                1 => own[at] = words[from],
                _ => drop(own.remove(at)),
            }
        }
        match Robot::from_urdf("r.urdf", &own.concat(), &free) {
            Ok(robot) => {
                good += 1;
                let _ = robot.mechanism.assemble();
            }
            Err(errors) => {
                bad += 1;
                assert_ne!(errors.len(), 0);
            }
        }
    }
    assert!(good > 100 && bad > 100, "{good} good, {bad} bad");
}
