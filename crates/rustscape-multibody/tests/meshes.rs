//! Solids from files with triangles.

mod common;

use std::fmt::Write;
use std::path::{Path, PathBuf};

use common::{advance, all_near, assembled, near, precise, simulator, text, value};
use rustscape_multibody::{
    BodyId, Contact, Frame, Import, Joint, MassProperties, Mechanism, Mesh, Robot, Shape,
};

/// The corners and sides of a block between two points, anticlockwise as seen
/// from outside.
fn block(low: [f64; 3], high: [f64; 3]) -> (Vec<[f64; 3]>, Vec<[usize; 4]>) {
    let corner = |k: usize| std::array::from_fn(|n| if k >> n & 1 == 1 { high[n] } else { low[n] });
    let sides =
        [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    ((0..8).map(corner).collect(), sides.to_vec())
}

fn triangles(sides: &[[usize; 4]]) -> Vec<[usize; 3]> {
    sides.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]).collect()
}

const LOW: [f64; 3] = [10.0, -20.0, 5.0];
const HIGH: [f64; 3] = [40.0, 30.0, 25.0];

/// The block from [`LOW`] to [`HIGH`] in each kind of file.
fn stl(binary: bool, triangles: &[[usize; 3]]) -> Vec<u8> {
    let (corners, _) = block(LOW, HIGH);
    if binary {
        let mut bytes = b"solid that is binary".to_vec();
        bytes.resize(80, b' ');
        bytes.extend(u32::try_from(triangles.len()).unwrap().to_le_bytes());
        for triangle in triangles {
            bytes.extend([0; 12]);
            for x in triangle.iter().flat_map(|k| corners[*k]) {
                #[allow(clippy::cast_possible_truncation)]
                bytes.extend((x as f32).to_le_bytes());
            }
            bytes.extend([0; 2]);
        }
        return bytes;
    }
    let mut own = "solid block\n".to_owned();
    for triangle in triangles {
        own += "facet normal 0 0 0\n outer loop\n";
        for [x, y, z] in triangle.map(|k| corners[k]) {
            writeln!(own, "  vertex {x:e} {y} {z}").unwrap();
        }
        own += " endloop\nendfacet\n";
    }
    (own + "endsolid block\n").into_bytes()
}

fn obj() -> Vec<u8> {
    let (corners, sides) = block(LOW, HIGH);
    let mut own = "# a block\no block\n".to_owned();
    for [x, y, z] in corners {
        writeln!(own, "v {x} {y} \\\n {z}").unwrap();
    }
    own += "vn 0 0 1\n";
    for [a, b, c, d] in sides {
        // From the first and from the last corner.
        writeln!(own, "f {}//1 {}/1/1 {} {}", a + 1, b + 1, c + 1, d.cast_signed() - 8).unwrap();
    }
    own.into_bytes()
}

/// Two nodes, of which the outer one is moved and turned and the inner one is
/// stretched and mirrors a unit cube.
fn gltf(buffer: &str) -> (Vec<u8>, String) {
    let (corners, sides) = block([0.0; 3], [1.0; 3]);
    let mut data: Vec<u8> = Vec::new();
    for x in corners.iter().flatten() {
        #[allow(clippy::cast_possible_truncation)]
        data.extend((*x as f32).to_le_bytes());
    }
    for k in triangles(&sides).iter().flatten() {
        data.extend(u16::try_from(*k).unwrap().to_le_bytes());
    }
    // In glTF, up is y: (x, y, z) here is (x, z, -y) there.
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let text = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[1]}}],
        "nodes":[{{"mesh":0,"scale":[-30,50,20],"translation":[30,0,0]}},
          {{"children":[0],"translation":[10,5,20],"rotation":[{},0,0,{half}]}}],
        "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"count":8,"type":"VEC3"}},
          {{"bufferView":1,"componentType":5123,"count":36,"type":"SCALAR"}}],
        "bufferViews":[{{"buffer":0,"byteLength":96}},{{"buffer":0,"byteOffset":96,"byteLength":72}}],
        "buffers":[{{{buffer}"byteLength":168}}]}}"#,
        -half
    );
    (data, text)
}

fn base64(bytes: &[u8]) -> String {
    let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut own = String::new();
    for group in bytes.chunks(3) {
        let bits = (0..3)
            .fold(0, |bits, k| bits << 8 | usize::from(group.get(k).copied().unwrap_or_default()));
        for k in 0..=group.len() {
            own.push(char::from(letters[bits >> (18 - 6 * k) & 63]));
        }
    }
    while !own.len().is_multiple_of(4) {
        own.push('=');
    }
    own
}

fn glb() -> Vec<u8> {
    let (data, text) = gltf("");
    let mut text = text.into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let size = |own: usize| u32::try_from(own).unwrap().to_le_bytes();
    let mut own = b"glTF\x02\0\0\0".to_vec();
    own.extend(size(28 + text.len() + data.len()));
    own.extend(size(text.len()));
    own.extend(b"JSON");
    own.extend(text);
    own.extend(size(data.len()));
    own.extend(b"BIN\0");
    own.extend(data);
    own
}

/// The same block in all kinds of files, with names.
fn files() -> Vec<(&'static str, Vec<u8>)> {
    let (_, sides) = block(LOW, HIGH);
    let (data, _) = gltf("");
    let inside =
        gltf(&format!(r#""uri":"data:application/octet-stream;base64,{}","#, base64(&data)));
    vec![
        ("text.stl", stl(false, &triangles(&sides))),
        ("bytes.STL", stl(true, &triangles(&sides))),
        ("block.obj", obj()),
        ("block.gltf", inside.1.into_bytes()),
        ("block.glb", glb()),
    ]
}

/// Mass, centre and inertia of a block follow from its edges in mm.
#[test]
fn blocks_weigh_what_they_should() {
    let expected = MassProperties::block(7850.0 * 0.03 * 0.05 * 0.02, [0.03, 0.05, 0.02]);
    for (name, bytes) in files() {
        let mesh = Mesh::read(name, &bytes, 0.001).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!((mesh.corners().len(), mesh.triangles().len()), (8, 12), "{name}");
        assert!(mesh.is_closed());
        let own = mesh.mass_properties(7850.0).unwrap();
        // The numbers of some files have 24 bits.
        let digits = 1e-6;
        near(own.mass, expected.mass, digits * expected.mass);
        all_near(&own.centre, &[0.025, 0.005, 0.015], digits * 0.05);
        for (own, expected) in own.inertia.iter().zip(expected.inertia) {
            all_near(own, &expected, digits * 1e-4);
        }
    }
}

#[test]
fn holes_and_mirrors_keep_the_volume_right() {
    let (mut corners, sides) = block([0.0; 3], [3.0; 3]);
    let mut all = triangles(&sides);
    let (hole, _) = block([1.0; 3], [2.0; 3]);
    corners.extend(hole);
    all.extend(triangles(&sides).into_iter().map(|[a, b, c]| [a + 8, c + 8, b + 8]));
    let mesh = Mesh::new("hollow", corners.clone(), all.clone()).unwrap();
    let own = mesh.mass_properties(2.0).unwrap();
    near(own.mass, 2.0 * 26.0, 1e-12);
    // Steiner's theorem is not needed, since both have one centre.
    near(own.inertia[0][0], 2.0 * (27.0 * 18.0 - 2.0) / 12.0, 1e-11);
    // All triangles the other way round, and a mirror.
    let turned = all.iter().map(|[a, b, c]| [*a, *c, *b]).collect();
    let turned = Mesh::new("turned", corners, turned).unwrap().mass_properties(2.0).unwrap();
    near(turned.mass, 52.0, 1e-12);
    let mirrored = mesh.scaled([-1.0, 1.0, 1.0]).unwrap().mass_properties(2.0).unwrap();
    all_near(&mirrored.centre, &[-1.5, 1.5, 1.5], 1e-12);
}

#[test]
fn open_surfaces_are_refused_with_the_place() {
    let (_, sides) = block(LOW, HIGH);
    let mut some = triangles(&sides);
    // The triangle with the corners 0, 2 and 3 in the plane z = 5 mm.
    some.remove(0);
    let mesh = Mesh::read("lid.stl", &stl(true, &some), 0.001).unwrap();
    assert!(!mesh.is_closed());
    let error = mesh.mass_properties(1000.0).unwrap_err();
    assert_eq!(error.code.as_deref(), Some("open-mesh"));
    let message = error.to_string();
    for part in ["lid.stl", "is not closed", "from (", "5.000000) mm", "3 edges"] {
        assert!(message.contains(part), "{part}: {message}");
    }
    let corners = ["(10.000000, -20.000000, 5.000000)", "(10.000000, 30.000000, 5.000000)"];
    assert!(corners.iter().any(|own| message.contains(own)), "{message}");
    // One triangle that faces the other way.
    let mut some = triangles(&sides);
    some[0].swap(1, 2);
    let mesh = Mesh::read("twist.stl", &stl(true, &some), 0.001).unwrap();
    let message = mesh.mass_properties(1000.0).unwrap_err().to_string();
    assert!(message.contains("do not face the same way"), "{message}");
}

/// A part beside the others must not count as missing.
#[test]
fn parts_that_are_inside_out_are_refused() {
    let solid =
        |flipped: bool| {
            let (mut corners, sides) = block([0.0; 3], [2.0; 3]);
            let mut all = triangles(&sides);
            corners.extend(block([2.1, 0.5, 0.5], [2.6, 1.0, 1.0]).0);
            all.extend(triangles(&sides).into_iter().map(|[a, b, c]| {
                if flipped { [a + 8, c + 8, b + 8] } else { [a + 8, b + 8, c + 8] }
            }));
            Mesh::new("pair", corners, all).unwrap().mass_properties(1.0)
        };
    near(solid(false).unwrap().mass, 8.125, 1e-12);
    let message = solid(true).unwrap_err().to_string();
    assert!(message.contains("(2100.000000, 500.000000, 500.000000) mm is inside"), "{message}");
}

/// The squares of such lengths are zero.
#[test]
fn tiny_open_surfaces_do_no_harm() {
    let text = b"v 0 0 0\nv 1e-200 0 0\nv 0 1e-200 0\nf 1 2 3";
    let error = Mesh::read("a.obj", text, 1.0).unwrap().mass_properties(1.0).unwrap_err();
    assert_eq!(error.code.as_deref(), Some("open-mesh"));
}

/// Other programs write `SOLID`, a mark in front, or other ends of lines.
#[test]
fn texts_of_other_programs_are_read() {
    let (_, sides) = block(LOW, HIGH);
    let stl = String::from_utf8(stl(false, &triangles(&sides))).unwrap();
    let obj = String::from_utf8(obj()).unwrap();
    for (name, text) in [("a.stl", stl.clone()), ("a.obj", obj)] {
        for text in
            [format!("\u{feff}{text}"), text.replace('\n', "\r\n"), text.replace('\n', "\r")]
        {
            let mesh = Mesh::read(name, text.as_bytes(), 1.0).unwrap();
            assert_eq!((mesh.triangles().len(), mesh.is_closed()), (12, true), "{name}");
        }
    }
    let mesh = Mesh::read("a.stl", stl.to_uppercase().as_bytes(), 1.0).unwrap();
    assert_eq!(mesh.triangles().len(), 12);
}

/// A small file must not take gigabytes: each object takes more than 600 bytes.
#[test]
fn descriptions_with_very_many_objects_are_refused() {
    let nested = format!("{}0{},", "{\"a\":".repeat(100), "}".repeat(100)).repeat(11_000);
    let text = format!(r#"{{"asset":{{"version":"2.0"}},"extras":[{nested}0]}}"#);
    let message = refused("a.gltf", text.as_bytes());
    assert!(message.contains("too long"), "{message}");
}

/// Corners that differ by rounding are the same one.
#[test]
fn small_gaps_are_closed() {
    let (corners, sides) = block([0.0; 3], [1.0; 3]);
    let mut soup = Vec::new();
    for (k, corner) in triangles(&sides).iter().flatten().enumerate() {
        soup.push(corners[*corner].map(|x| x + 1e-8 * f64::from(u8::try_from(k % 7).unwrap())));
    }
    let every = (0..soup.len() / 3).map(|k| [3 * k, 3 * k + 1, 3 * k + 2]).collect();
    let mesh = Mesh::new("rounded", soup, every).unwrap();
    near(mesh.mass_properties(1.0).unwrap().mass, 1.0, 1e-6);
}

fn refused(name: &str, bytes: &[u8]) -> String {
    Mesh::read(name, bytes, 1.0).unwrap_err().to_string()
}

#[test]
fn broken_files_are_refused_with_a_reason() {
    let (_, sides) = block(LOW, HIGH);
    let whole = stl(true, &triangles(&sides));
    let cases: [(&str, &[u8], &str); 15] = [
        ("a.stl", &whole[..200], "ends early: 12 triangles need 684 bytes, and it has 200"),
        ("a.dae", b"", "`.stl`"),
        ("a.stl", b"hello", "no STL"),
        ("a.stl", b"solid\nfacet\nvertex 1 2\n", "line 3"),
        ("a.stl", b"solid\nfacet\nvertex 1 2 nan\nvertex 1 2 3\nvertex 1 1 1\nendfacet", "finite"),
        ("a.stl", b"solid\nendsolid", "no triangles"),
        ("a.obj", b"v 0 0 0\nf 1 2 3", "line 2"),
        ("a.obj", b"v 0 0 0\nv 1 1 1\nf 1 2 -9223372036854775808", "unknown corner"),
        ("a.obj", b"v 0 0 0\nf 1 1 1", "no triangles"),
        ("a.gltf", b"{}", "glTF 2"),
        ("a.gltf", b"{\"asset\"", "JSON"),
        (
            "a.gltf",
            br#"{"asset":{"version":"2.0"},"extensionsRequired":["KHR_draco_mesh_compression"]}"#,
            "KHR_draco",
        ),
        (
            "a.gltf",
            br#"{"asset":{"version":"2.0"},"buffers":[{"uri":"http://example.org/a.bin"}]}"#,
            "another file",
        ),
        (
            "a.gltf",
            br#"{"asset":{"version":"2.0"},"nodes":[{"children":[1]},{"children":[1]}]}"#,
            "not a tree",
        ),
        ("a.glb", b"glTF\x02\0\0\0\xff\xff\xff\xff\xff\xff\xff\xffJSON", "ends early"),
    ];
    for (name, bytes, part) in cases {
        let message = refused(name, bytes);
        assert!(message.contains(part), "{part}: {message}");
    }
    // A count that would need more memory than any computer has.
    let (_, text) = gltf("");
    let mut long = glb();
    let place = long.windows(9).position(|own| own == b"\"count\":8").unwrap();
    long.splice(place..place + 9, *b"\"count\":8888888888888888888");
    let shift = 19 - 1;
    let size = u32::try_from(text.len().next_multiple_of(4) + shift).unwrap();
    long[12..16].copy_from_slice(&size.to_le_bytes());
    let message = refused("a.glb", &long);
    assert!(message.contains("beyond the end") || message.contains("JSON"), "{message}");
    for scale in [0.0, f64::NAN, f64::INFINITY, 1e300] {
        assert!(Mesh::read("a.stl", &whole, scale).is_err());
    }
    assert!(Mesh::read("a.stl", &whole, 1.0).unwrap().mass_properties(-1.0).is_err());
}

/// Cuts and changes all kinds of files. None may panic, and whatever is read
/// must have a finite mass or a reason why not.
#[test]
fn damaged_files_do_no_harm() {
    let mut state = 88_172_645_463_325_252_u64;
    let mut roll = |most: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state >> 33).unwrap() % most
    };
    let numbers = ["-1", "99999999999", "1e999", "null", "[]", "0", "5125", "4294967295"];
    let (mut good, mut bad) = (0, 0);
    for (name, bytes) in files() {
        for round in 0..3000 {
            let mut own = bytes.clone();
            for _ in 0..=roll(3) {
                let place = roll(own.len());
                match roll(4) {
                    0 => own.truncate(place.max(1)),
                    1 => own[place] = u8::try_from(roll(256)).unwrap(),
                    2 => own[place] ^= 1 << roll(8),
                    _ => {
                        let end = (place + roll(6)).min(own.len());
                        own.splice(place..end, numbers[round % numbers.len()].bytes());
                    }
                }
            }
            match Mesh::read(name, &own, 0.001).and_then(|mesh| mesh.mass_properties(1.0)) {
                Ok(mass) => {
                    good += 1;
                    assert!(mass.mass.is_finite() && mass.mass > 0.0);
                }
                Err(error) => {
                    bad += 1;
                    assert_ne!(error.message, "");
                }
            }
        }
    }
    assert!(good > 100 && bad > 1000, "{good} {bad}");
}

/// A new directory for a test.
fn directory(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn parts_of_a_file_are_only_read_from_its_folder() {
    let root = directory("parts");
    let inside = root.join("inside");
    std::fs::create_dir_all(&inside).unwrap();
    let (data, _) = gltf("");
    std::fs::write(inside.join("my data.bin"), &data).unwrap();
    std::fs::write(root.join("secret.bin"), &data).unwrap();
    let open = |uri: &str| {
        let path = inside.join("block.gltf");
        std::fs::write(&path, gltf(&format!(r#""uri":"{uri}","#)).1).unwrap();
        Mesh::open(&path, 0.001).map_err(|error| error.to_string())
    };
    assert_eq!(open("my%20data.bin").unwrap().triangles().len(), 12);
    let absolute = root.join("secret.bin").display().to_string().replace('\\', "/");
    let link = "../inside/../secret.bin";
    for uri in ["../secret.bin", "%2e%2e/secret.bin", link, &absolute, "file:///etc/hosts", ""] {
        let message = open(uri).unwrap_err();
        assert!(message.contains("is not read"), "{uri}: {message}");
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("secret.bin"), inside.join("link.bin")).unwrap();
        assert!(open("link.bin").unwrap_err().contains("not in the folder"));
    }
    assert!(Mesh::open(&inside, 1.0).unwrap_err().to_string().contains("no file"));
    assert!(Mesh::open(root.join("missing.stl"), 1.0).is_err());
}

/// A mesh of a block falls on a block as the block itself does.
#[test]
fn meshes_touch_like_their_hull() {
    let size = [0.03, 0.05, 0.02];
    let (name, bytes) = files().remove(1);
    let mesh = Mesh::read(name, &bytes, 0.001).unwrap();
    let mass = mesh.mass_properties(7850.0).unwrap();
    for floor in
        [Shape::Plane, Shape::Block { size: [1.0, 1.0, 0.0] }, Shape::Sphere { radius: 1.0 }]
    {
        let (floor, below) = match floor {
            Shape::Block { size: [x, y, _] } => (Shape::Block { size: [x, y, 0.1] }, -0.05),
            Shape::Sphere { .. } => (floor, -1.0),
            _ => (floor, 0.0),
        };
        let mut m = Mechanism::new("drop");
        let body = m.body("b", mass);
        // The middle of the side below is above the origin.
        let start = Joint::prismatic([0.0, 0.0, 1.0]).starting_at(&[0.001]);
        let place = Frame::at([-0.025, -0.005, -0.005]);
        m.joint("j", BodyId::GROUND, body, start.on_parent(place));
        let below = (BodyId::GROUND, floor.at(Frame::at([0.0, 0.0, below])));
        m.contact("c", below, (body, Shape::Mesh(mesh.clone())), Contact::default());
        let own = assembled(&m);
        assert_eq!(own.warnings().len(), 0);
        let mut run = simulator(&own, precise(1e-6));
        advance(&mut run, 0.3);
        let names = ["c.push", "c.push1", "c.push2", "c.push3", "c.push4", "c.push5"];
        let names = names.into_iter().chain(["c.push6", "c.push7", "c.push8"]);
        let push: f64 = names.filter_map(|name| run.value(&format!("m.{name}"))).sum();
        near(push, 7850.0 * size.iter().product::<f64>() * 9.806_65, 1e-4);
        near(value(&run, "j.q"), 0.0, 1e-5);
    }
}

/// The film of a mesh has its triangles, and the mesh reader finds them again.
#[test]
fn films_show_meshes() {
    let (name, bytes) = files().remove(2);
    let mesh = Mesh::read(name, &bytes, 0.001).unwrap();
    let mut m = Mechanism::new("film");
    let body = m.body("b", mesh.mass_properties(1000.0).unwrap());
    m.joint("j", BodyId::GROUND, body, Joint::prismatic([0.0, 0.0, 1.0]));
    m.show(body, Shape::Mesh(mesh.clone()), [1.0, 0.0, 0.0, 1.0]);
    let own = assembled(&m);
    let mut film = own.record();
    film.add(0.0, &own.start()).unwrap();
    let again = Mesh::read("film.glb", &film.to_glb().unwrap(), 1.0).unwrap();
    let (one, two) = (mesh.mass_properties(1.0).unwrap(), again.mass_properties(1.0).unwrap());
    near(one.mass, two.mass, 1e-6 * one.mass);
    all_near(&one.centre, &two.centre, 1e-8);
}

const ROBOT: &str = r#"<robot name="r"><link name="base"><visual>
  <geometry><mesh filename="FILE" scale="0.001 0.001 0.001"/></geometry></visual>
  <collision><geometry><mesh filename="FILE" scale="0.001 0.001 0.001"/></geometry></collision>
  <inertial><mass value="1"/><inertia ixx="1" iyy="1" izz="1"/></inertial></link></robot>"#;

/// Paths of packages and beside the description, and none outside the folder.
#[test]
fn robots_find_their_meshes_in_one_folder() {
    let root = directory("robots");
    let (place, meshes) = (root.join("arm/urdf"), root.join("arm/meshes"));
    std::fs::create_dir_all(&place).unwrap();
    std::fs::create_dir_all(&meshes).unwrap();
    let (name, bytes) = files().remove(1);
    std::fs::write(meshes.join(name), &bytes).unwrap();
    std::fs::write(root.join(name), &bytes).unwrap();
    std::fs::write(meshes.join("part.dae"), "").unwrap();
    let read = |mesh: &str, folder: &Path| {
        let path = place.join("arm.urdf");
        std::fs::write(&path, ROBOT.replace("FILE", mesh)).unwrap();
        let contact = Some(Contact::default());
        let import = Import {
            meshes: Some(folder.into()),
            ground: contact,
            floating: true,
            ..Import::default()
        };
        let arm = Robot::open(&path, &import).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let own = assembled(&arm.mechanism);
        // The collision has eight corners that touch the ground.
        let touches = rustscape_ir::Assembly::results(&own);
        let touches = touches.iter().any(|(name, _)| name == "base_contact.gap8");
        (touches, text(own.warnings()))
    };
    let inside = root.join("arm");
    let fine = [
        ("package://arm/meshes/bytes.STL", &root),
        ("package://arm/meshes/bytes.STL", &inside),
        ("../meshes/bytes.STL", &inside),
        ("../meshes/bytes.STL", &root),
    ];
    for (mesh, folder) in fine {
        assert_eq!(read(mesh, folder), (true, String::new()), "{mesh}");
    }
    let absolute = root.join("bytes.STL").display().to_string().replace('\\', "/");
    let refused = [
        ("../../bytes.STL", "not in the folder"),
        ("package://../bytes.STL", "not in the folder"),
        (&absolute, "must be relative"),
        ("file:///etc/hosts", "no relative path"),
        ("https://example.org/bytes.STL", "no relative path"),
        ("package://arm/meshes/missing.stl", "cannot read"),
        ("../meshes/part.dae", "`.stl`"),
    ];
    for (mesh, part) in refused {
        let (touches, warnings) = read(mesh, &inside);
        assert!(!touches && warnings.contains(part), "{part}: {warnings}");
    }
}
