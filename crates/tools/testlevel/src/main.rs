//! `testlevel <out>`: writes the level a walking character is tried on, `level.gltf` and `level.bin`
//! in `<out>`, in metres with y up and the floor's top at y = 0.
//!
//! It is a floor that goes as far as can be seen, concrete tiles a metre square, and in a row across it, each in a lane of its own and each a mesh named
//! after what it is, so a test finds it by name (`ramp_10`, `stairs_15`, `ledge_30`, `low_ceiling`):
//!
//! - three ramps, of 10, 25 and 35 degrees, each a slope 3 metres along the floor to a landing 2 metres long;
//! - two flights of 10 stairs, risers of 15 and of 20 centimetres, treads of 30, to a landing;
//! - a ledge, a step of 30 centimetres, 3 metres deep;
//! - a ceiling 1.5 metres up, over a tunnel 5 metres long and 2.5 wide.
//!
//! The castle behind the start isn't here: `example/level` builds it with its own `castle.som`, of the stone drawn here (`textures/stone_*.png`, with a height map the renderer
//! looks into, `SOM_materials_height`).
//!
//! The lanes are 2.5 wide and 3 apart, from z = -9 to 9, in that order, starting at x = 4 with the
//! flat floor before them. The floor is `FLOOR` metres each way from the origin: a glTF has no infinity, and
//! that is as far as the horizon.
//!
//! Every surface is a PBR material with pictures of its own, drawn by `textures.rs` (so nothing is downloaded and the same ones come out each
//! time) and written to `<out>/textures`: concrete for the floor, ribbed paint (green, yellow and red) for the ramps, steel tread plate for the
//! stairs, wood for the ledge and board-formed concrete for the tunnel. Each has a colour, a normal map, and one picture of
//! occlusion, roughness and metalness; the faces are mapped to them flat, in metres, so a texel is as big wherever it is.

mod textures;

use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

/// Where the features start along the floor.
const START: f32 = 4.0;
/// How wide a lane is, and how far apart their middles are.
const LANE: f32 = 2.5;
const PITCH: f32 = 3.0;
/// How far a ramp's slope runs along the floor, and how long its landing is.
const RUN: f32 = 3.0;
const LANDING: f32 = 2.0;
/// A step's tread, and how many a flight has.
const TREAD: f32 = 0.3;
const STEPS: usize = 10;
/// How far the floor goes from the origin each way, and how thick the slab under it is.
const FLOOR: f32 = 5000.0;
const SLAB: f32 = 0.5;

type V = [f32; 3];

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: V) -> V {
    let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    [a[0] / n, a[1] / n, a[2] / n]
}

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Triangles with a normal each, flat: what one mesh is made of.
#[derive(Default)]
struct Mesh {
    positions: Vec<V>,
    normals: Vec<V>,
    /// Where each vertex is in the pictures it is textured by.
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    /// How many metres a repeat of the pictures covers: what a face is mapped by. 0 for a mesh that has no pictures.
    repeat: f32,
}

impl Mesh {
    /// A mesh whose faces are mapped to pictures that cover `repeat` metres.
    fn textured(repeat: f32) -> Mesh {
        Mesh { repeat, ..Mesh::default() }
    }

    /// Where `point` of a face with `normal` is in the picture: laid flat, in metres, so that a texel is as big whichever way the face
    /// goes. Along the face `u` runs the way `x` does (or `z`, for a face across the way), `v` runs down the picture, and with the
    /// normal they are a hand's three fingers, which is what a normal map is drawn for.
    fn uv(&self, normal: V, point: V) -> [f32; 2] {
        let axis = if normal[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let along = dot(axis, normal);
        let u = unit([axis[0] - normal[0] * along, axis[1] - normal[1] * along, axis[2] - normal[2] * along]);
        let v = cross(u, normal);
        [dot(point, u) / self.repeat, dot(point, v) / self.repeat]
    }

    /// A quad whose corners go anticlockwise seen from the side it faces.
    fn quad(&mut self, a: V, b: V, c: V, d: V) {
        let normal = unit(cross(sub(b, a), sub(c, a)));
        let first = self.positions.len() as u32;
        for corner in [a, b, c, d] {
            self.positions.push(corner);
            self.normals.push(normal);
            if self.repeat > 0.0 {
                let uv = self.uv(normal, corner);
                self.uvs.push(uv);
            }
        }
        self.indices.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
    }

    /// The box from `lo` to `hi`, less its top and its bottom if they're not wanted.
    fn cuboid(&mut self, lo: V, hi: V, top: bool, bottom: bool) {
        let [x0, y0, z0] = lo;
        let [x1, y1, z1] = hi;
        self.quad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]); // +z
        self.quad([x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]); // -z
        self.quad([x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]); // +x
        self.quad([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]); // -x
        if top {
            self.quad([x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0]);
        }
        if bottom {
            self.quad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]);
        }
    }

    /// A ramp from `x0` rising to `height` over `run`, then flat for `landing`, across `z0` to `z1`, standing on
    /// the floor: its side is the quadrilateral `(0, 0)`, `(run + landing, 0)`, `(run + landing, h)`, `(run, h)`.
    fn ramp(&mut self, x0: f32, run: f32, landing: f32, height: f32, z0: f32, z1: f32) {
        let end = x0 + run + landing;
        let (top_start, top_end) = (x0 + run, end);
        // The slope, the landing and the wall at the end.
        self.quad([x0, 0.0, z1], [top_start, height, z1], [top_start, height, z0], [x0, 0.0, z0]);
        self.quad([top_start, height, z1], [top_end, height, z1], [top_end, height, z0], [top_start, height, z0]);
        self.quad([end, 0.0, z1], [end, 0.0, z0], [end, height, z0], [end, height, z1]);
        // Each side, a trapezoid.
        self.quad([x0, 0.0, z1], [end, 0.0, z1], [end, height, z1], [top_start, height, z1]);
        self.quad([end, 0.0, z0], [x0, 0.0, z0], [top_start, height, z0], [end, height, z0]);
    }

    /// `STEPS` stairs from `x0`, each `riser` higher than the one before and `TREAD` deep, then a landing.
    fn stairs(&mut self, x0: f32, riser: f32, landing: f32, z0: f32, z1: f32) {
        for i in 0..STEPS {
            let (front, back) = (x0 + TREAD * i as f32, x0 + TREAD * (i + 1) as f32);
            let (low, high) = (riser * i as f32, riser * (i + 1) as f32);
            // The tread, the riser below it, and the column of the side under the step.
            self.quad([front, high, z1], [back, high, z1], [back, high, z0], [front, high, z0]);
            self.quad([front, low, z0], [front, low, z1], [front, high, z1], [front, high, z0]);
            self.quad([front, 0.0, z1], [back, 0.0, z1], [back, high, z1], [front, high, z1]);
            self.quad([back, 0.0, z0], [front, 0.0, z0], [front, high, z0], [back, high, z0]);
        }
        let (start, end, height) = (x0 + TREAD * STEPS as f32, x0 + TREAD * STEPS as f32 + landing, riser * STEPS as f32);
        self.quad([start, height, z1], [end, height, z1], [end, height, z0], [start, height, z0]);
        self.quad([end, 0.0, z1], [end, 0.0, z0], [end, height, z0], [end, height, z1]);
        self.quad([start, 0.0, z1], [end, 0.0, z1], [end, height, z1], [start, height, z1]);
        self.quad([end, 0.0, z0], [start, 0.0, z0], [start, height, z0], [end, height, z0]);
    }
}

/// The surfaces `textures::all` draws, by their place there.
const FLOOR_SET: usize = 0;
const PAINT_SET: usize = 1;
const STEEL_SET: usize = 2;
const WOOD_SET: usize = 3;
const CONCRETE_SET: usize = 4;

/// A material: its name, which surface's pictures it has, and the tint they're multiplied by (the colour of a metal is its tint).
struct Material {
    name: &'static str,
    surface: usize,
    tint: [f32; 4],
}

/// What's in the file as it's made: the meshes, each with the material it's of, and the surfaces the materials are of.
struct Level {
    materials: Vec<Material>,
    meshes: Vec<(String, usize, Mesh)>,
    surfaces: Vec<textures::Set>,
}

impl Level {
    fn material(&mut self, name: &'static str, surface: usize, tint: [f32; 3]) -> usize {
        self.materials.push(Material { name, surface, tint: [tint[0], tint[1], tint[2], 1.0] });
        self.materials.len() - 1
    }

    /// A mesh mapped to the pictures of `surface`.
    fn mesh_of(&self, surface: usize) -> Mesh {
        Mesh::textured(self.surfaces[surface].metres)
    }

    fn add(&mut self, name: impl Into<String>, material: usize, mesh: Mesh) {
        self.meshes.push((name.into(), material, mesh));
    }
}

/// The height a ramp of `degrees` reaches over its run.
fn rise(degrees: f32) -> f32 {
    RUN * degrees.to_radians().tan()
}

fn level() -> Level {
    let mut level = Level { materials: Vec::new(), meshes: Vec::new(), surfaces: textures::all() };

    // The floor: one square, `FLOOR` each way, of concrete tiles that repeat so that a size can be read off them, on a slab.
    let concrete_tiles = level.material("floor", FLOOR_SET, [1.0, 1.0, 1.0]);
    let mut floor = level.mesh_of(FLOOR_SET);
    floor.quad([-FLOOR, 0.0, FLOOR], [FLOOR, 0.0, FLOOR], [FLOOR, 0.0, -FLOOR], [-FLOOR, 0.0, -FLOOR]);
    level.add("floor", concrete_tiles, floor);
    let slab = level.material("slab", CONCRETE_SET, [0.7, 0.7, 0.7]);
    let mut under = level.mesh_of(CONCRETE_SET);
    under.cuboid([-FLOOR, -SLAB, -FLOOR], [FLOOR, 0.0, FLOOR], false, true);
    level.add("slab", slab, under);

    // The lanes, from -z: where each one's middle is.
    let lane = |n: usize| (-9.0 + PITCH * n as f32 - LANE / 2.0, -9.0 + PITCH * n as f32 + LANE / 2.0);

    // Painted ribs, the paint's colour being the material's tint.
    let ramps = [(10.0, [0.25, 0.62, 0.30]), (25.0, [0.88, 0.70, 0.15]), (35.0, [0.80, 0.22, 0.18])];
    for (n, (degrees, paint)) in ramps.into_iter().enumerate() {
        let material = level.material(["ramp_10", "ramp_25", "ramp_35"][n], PAINT_SET, paint);
        let (z0, z1) = lane(n);
        let mut mesh = level.mesh_of(PAINT_SET);
        mesh.ramp(START, RUN, LANDING, rise(degrees), z0, z1);
        level.add(format!("ramp_{}", degrees as i32), material, mesh);
    }

    // Steel, tinted a little: the colour of a metal is how it reflects.
    let flights = [(0.15, "stairs_15", [0.80, 0.90, 1.0]), (0.20, "stairs_20", [1.0, 0.90, 0.80])];
    for (n, (riser, name, steel)) in flights.into_iter().enumerate() {
        let material = level.material(name, STEEL_SET, steel);
        let (z0, z1) = lane(3 + n);
        let mut mesh = level.mesh_of(STEEL_SET);
        mesh.stairs(START, riser, LANDING, z0, z1);
        level.add(name, material, mesh);
    }

    let wood = level.material("ledge_30", WOOD_SET, [1.0, 1.0, 1.0]);
    let (z0, z1) = lane(5);
    let mut ledge = level.mesh_of(WOOD_SET);
    ledge.cuboid([START, 0.0, z0], [START + 3.0, 0.3, z1], true, false);
    level.add("ledge_30", wood, ledge);

    // A tunnel whose ceiling is 1.5 metres up: two walls and a roof, over 5 metres.
    let tunnel_concrete = level.material("low_ceiling", CONCRETE_SET, [0.85, 0.90, 1.0]);
    let (z0, z1) = lane(6);
    let (x0, x1) = (START, START + 5.0);
    let mut tunnel = level.mesh_of(CONCRETE_SET);
    tunnel.cuboid([x0, 0.0, z0 - 0.2], [x1, 1.8, z0], true, false);
    tunnel.cuboid([x0, 0.0, z1], [x1, 1.8, z1 + 0.2], true, false);
    tunnel.cuboid([x0, 1.5, z0], [x1, 1.8, z1], true, true);
    level.add("low_ceiling", tunnel_concrete, tunnel);

    level
}

/// The file: the JSON of the glTF and the bytes it points to.
fn gltf(level: &Level) -> (Value, Vec<u8>) {
    let mut bin: Vec<u8> = Vec::new();
    let (mut views, mut accessors, mut meshes, mut nodes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for (name, material, mesh) in &level.meshes {
        let mut view = |bytes: Vec<u8>, target: u32, bin: &mut Vec<u8>| {
            while bin.len() % 4 != 0 {
                bin.push(0);
            }
            views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len(), "target": target}));
            bin.extend(bytes);
            views.len() - 1
        };
        let floats = |data: &[V]| -> Vec<u8> { data.iter().flatten().flat_map(|f| f.to_le_bytes()).collect() };
        let low: Vec<f32> = (0..3).map(|k| mesh.positions.iter().map(|p| p[k]).fold(f32::MAX, f32::min)).collect();
        let high: Vec<f32> = (0..3).map(|k| mesh.positions.iter().map(|p| p[k]).fold(f32::MIN, f32::max)).collect();
        let positions = view(floats(&mesh.positions), 34962, &mut bin);
        let normals = view(floats(&mesh.normals), 34962, &mut bin);
        let indices = view(mesh.indices.iter().flat_map(|i| i.to_le_bytes()).collect(), 34963, &mut bin);
        // The picture's coordinates, where the mesh has them: the vertex after the normal.
        let uvs = (!mesh.uvs.is_empty()).then(|| {
            let bytes = mesh.uvs.iter().flatten().flat_map(|f| f.to_le_bytes()).collect();
            view(bytes, 34962, &mut bin)
        });
        let first = accessors.len();
        accessors.push(json!({"bufferView": positions, "componentType": 5126, "count": mesh.positions.len(), "type": "VEC3", "min": low, "max": high}));
        accessors.push(json!({"bufferView": normals, "componentType": 5126, "count": mesh.normals.len(), "type": "VEC3"}));
        accessors.push(json!({"bufferView": indices, "componentType": 5125, "count": mesh.indices.len(), "type": "SCALAR"}));
        let uv_accessor = uvs.map(|uvs| {
            accessors.push(json!({"bufferView": uvs, "componentType": 5126, "count": mesh.uvs.len(), "type": "VEC2"}));
            accessors.len() - 1
        });
        let mut attributes = json!({"POSITION": first, "NORMAL": first + 1});
        if let Some(uv) = uv_accessor {
            attributes["TEXCOORD_0"] = json!(uv);
        }
        meshes.push(json!({
            "name": name,
            "primitives": [{"attributes": attributes, "indices": first + 2, "material": material}],
        }));
        nodes.push(json!({"name": name, "mesh": meshes.len() - 1}));
    }
    // Each surface's three pictures, the images and the textures over them, three to a surface: colour, normal map, and the one of
    // occlusion (red), roughness (green) and metalness (blue).
    let mut images = Vec::new();
    for set in &level.surfaces {
        for kind in ["colour", "normal", "surface"] {
            images.push(json!({"uri": format!("textures/{}_{kind}.png", set.name), "name": format!("{} {kind}", set.name)}));
        }
    }
    // The heights of those that have them, after: each surface's, by its place, if it has one.
    let mut heights = Vec::new();
    for set in &level.surfaces {
        heights.push(set.height.as_ref().map(|_| {
            images.push(json!({"uri": format!("textures/{}_height.png", set.name), "name": format!("{} height", set.name)}));
            images.len() - 1
        }));
    }
    let textures_of: Vec<Value> = (0..images.len()).map(|i| json!({"source": i, "sampler": 0})).collect();
    let materials: Vec<Value> = (level.materials.iter())
        .map(|m| {
            let first = m.surface * 3;
            // The pictures give the roughness and the metalness as they are drawn: the factors don't change them.
            let mut material = json!({
                "name": m.name,
                "pbrMetallicRoughness": {
                    "baseColorFactor": m.tint,
                    "baseColorTexture": {"index": first},
                    "metallicFactor": 1.0,
                    "roughnessFactor": 1.0,
                    "metallicRoughnessTexture": {"index": first + 2},
                },
                "normalTexture": {"index": first + 1, "scale": 1.0},
                "occlusionTexture": {"index": first + 2, "strength": 1.0},
            });
            if let Some(height) = heights[m.surface] {
                material["extensions"] = json!({"SOM_materials_height": {"heightTexture": {"index": height}, "depth": level.surfaces[m.surface].depth}});
            }
            material
        })
        .collect();
    let scene: Vec<usize> = (0..nodes.len()).collect();
    let json = json!({
        "asset": {"version": "2.0", "generator": "som testlevel"},
        "extensionsUsed": ["SOM_materials_height"],
        "scene": 0,
        "scenes": [{"name": "level", "nodes": scene}],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{"uri": "level.bin", "byteLength": bin.len()}],
        // Repeating, filtered down with distance.
        "images": images,
        "samplers": [{"magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497}],
        "textures": textures_of,
    });
    (json, bin)
}

fn main() -> ExitCode {
    let Some(out) = std::env::args().nth(1) else {
        eprintln!("usage: testlevel <out>");
        return ExitCode::FAILURE;
    };
    let out = Path::new(&out);
    let level = level();
    let (json, bin) = gltf(&level);
    let castle = textures::castle();
    let written = std::fs::create_dir_all(out)
        .and_then(|_| std::fs::write(out.join("level.bin"), &bin))
        .and_then(|_| textures::write(&out.join("textures"), &level.surfaces))
        .and_then(|_| textures::write(&out.join("textures"), &castle))
        .and_then(|_| std::fs::write(out.join("level.gltf"), serde_json::to_string_pretty(&json).unwrap()));
    match written {
        Ok(()) => {
            let pictures = level.surfaces.iter().chain(&castle).map(|s| 3 + s.height.is_some() as usize).sum::<usize>();
            println!("wrote {}: {} meshes, {} bytes, and {pictures} pictures in textures/", out.join("level.gltf").display(), level.meshes.len(), bin.len());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}: {e}", out.display());
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every triangle's normal is the way its stored normal says, and the floor and each feature stand where they should.
    #[test]
    fn faces_point_the_way_their_normals_say() {
        for (name, _, mesh) in &level().meshes {
            for t in mesh.indices.chunks(3) {
                let p = |k: usize| mesh.positions[t[k] as usize];
                let wound = unit(cross(sub(p(1), p(0)), sub(p(2), p(0))));
                let said = mesh.normals[t[0] as usize];
                let dot = wound[0] * said[0] + wound[1] * said[1] + wound[2] * said[2];
                assert!(dot > 0.999, "{name}: a triangle faces {wound:?}, not {said:?}");
            }
        }
    }

    fn mesh(name: &str) -> Mesh {
        level().meshes.into_iter().find(|(n, _, _)| n == name).unwrap().2
    }

    /// How many faces of `mesh` face `normal`, each a quad of 4 vertices.
    fn facing(mesh: &Mesh, normal: V) -> usize {
        let near = |n: &V| (0..3).all(|k| (n[k] - normal[k]).abs() < 0.001);
        mesh.normals.iter().filter(|n| near(n)).count() / 4
    }

    /// A ramp's slope faces up and back along its way, the way a slope of its angle does.
    #[test]
    fn a_ramp_slope_faces_up_and_back() {
        for degrees in [10.0f32, 25.0, 35.0] {
            let a = degrees.to_radians();
            let ramp = mesh(&format!("ramp_{}", degrees as i32));
            assert_eq!(facing(&ramp, [-a.sin(), a.cos(), 0.0]), 1, "{degrees}");
            // The landing faces up, the end wall along the way, and each side across it.
            assert_eq!(facing(&ramp, [0.0, 1.0, 0.0]), 1);
            assert_eq!(facing(&ramp, [1.0, 0.0, 0.0]), 1);
            assert_eq!(facing(&ramp, [0.0, 0.0, 1.0]), 1);
            assert_eq!(facing(&ramp, [0.0, 0.0, -1.0]), 1);
        }
    }

    /// A flight's risers face the way a character comes from, and its treads face up.
    #[test]
    fn a_flights_risers_face_back_and_its_treads_up() {
        for name in ["stairs_15", "stairs_20"] {
            let flight = mesh(name);
            assert_eq!(facing(&flight, [-1.0, 0.0, 0.0]), STEPS, "{name}'s risers");
            assert_eq!(facing(&flight, [0.0, 1.0, 0.0]), STEPS + 1, "{name}'s treads and landing");
        }
    }

    /// The stairs rise by what they're named for, step to step and over the flight.
    #[test]
    fn the_stairs_rise_by_their_risers() {
        for (name, riser) in [("stairs_15", 0.15f32), ("stairs_20", 0.20)] {
            let top = mesh(name).positions.iter().map(|p| p[1]).fold(0.0, f32::max);
            assert!((top - riser * STEPS as f32).abs() < 0.0001, "{name} reaches {top}");
        }
    }

    #[test]
    fn the_ledge_is_30_centimetres_and_the_ceiling_1_5_metres_up() {
        let high = |m: &Mesh| m.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
        assert!((high(&mesh("ledge_30")) - 0.3).abs() < 0.0001);
        // The tunnel's underside of the roof, facing down, is 1.5 up.
        let tunnel = mesh("low_ceiling");
        let under: Vec<f32> = (tunnel.positions.iter().zip(&tunnel.normals)).filter(|(_, n)| n[1] < -0.5).map(|(p, _)| p[1]).collect();
        assert!(!under.is_empty() && under.iter().all(|y| (y - 1.5).abs() < 0.0001), "{under:?}");
    }

    #[test]
    fn the_ramps_rise_by_their_angles() {
        assert!((rise(10.0) - 0.529).abs() < 0.001);
        assert!((rise(25.0) - 1.399).abs() < 0.001);
        assert!((rise(35.0) - 2.100).abs() < 0.001);
    }

    #[test]
    fn the_file_names_every_feature() {
        let (json, bin) = gltf(&level());
        let names: Vec<&str> = json["nodes"].as_array().unwrap().iter().map(|n| n["name"].as_str().unwrap()).collect();
        for wanted in ["ramp_10", "ramp_25", "ramp_35", "stairs_15", "stairs_20", "ledge_30", "low_ceiling"] {
            assert!(names.contains(&wanted), "{wanted} isn't in {names:?}");
        }
        assert_eq!(json["buffers"][0]["byteLength"].as_u64().unwrap() as usize, bin.len());
    }
}

#[cfg(test)]
mod texture_tests {
    use super::*;

    /// The PNG holds the pixels it was given: inflated again, a row is a filter byte and the row.
    #[test]
    fn a_png_holds_its_pixels() {
        let rgb: Vec<u8> = (0..8 * 8 * 3).map(|i| (i * 7 % 251) as u8).collect();
        let png = textures::png(8, &rgb);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        // The first chunk is the header; find the data chunk and inflate it.
        let mut at = 8;
        let mut data = Vec::new();
        while at < png.len() {
            let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            if &png[at + 4..at + 8] == b"IDAT" {
                data.extend(&png[at + 8..at + 8 + length]);
            }
            at += 12 + length;
        }
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(&data).unwrap();
        let rows: Vec<u8> = raw.chunks(8 * 3 + 1).flat_map(|row| row[1..].to_vec()).collect();
        assert_eq!(rows, rgb);
    }

    /// Each surface tiles: across the join, where the last pixel meets the first, the colour changes no more than it does between neighbours
    /// elsewhere (they are drawn from noise that wraps, and shapes that repeat).
    #[test]
    fn the_surfaces_tile() {
        for set in textures::all().into_iter().chain(textures::castle()) {
            let size = set.size;
            let pixel = |x: usize, y: usize, k: usize| set.colour[(y * size + x) * 3 + k] as i32;
            let (mut inside, mut join) = (0, 0);
            for y in 0..size {
                for k in 0..3 {
                    inside = inside.max((pixel(size / 2, y, k) - pixel(size / 2 + 1, y, k)).abs());
                    join = join.max((pixel(size - 1, y, k) - pixel(0, y, k)).abs());
                }
            }
            // A seam would be as big as the colours' range; a join is as big as the biggest step inside, or little more.
            assert!(join <= inside.max(60) + 40, "{}: {join} across the join, {inside} inside", set.name);
        }
    }

    #[test]
    fn the_normals_are_unit_length_and_face_out_of_the_surface() {
        for set in textures::all().into_iter().chain(textures::castle()) {
            for texel in set.normal.chunks(3) {
                let n: Vec<f32> = texel.iter().map(|&b| b as f32 / 255.0 * 2.0 - 1.0).collect();
                let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                assert!((length - 1.0).abs() < 0.03, "{}: a normal is {length} long", set.name);
                assert!(n[2] > 0.0, "{}: a normal faces into the surface", set.name);
            }
        }
    }

    /// Metals are metal and the rest aren't: the steel's metalness (blue of the surface picture) is 1 and the others' 0.
    #[test]
    fn only_the_steel_is_metal() {
        for (i, set) in textures::all().iter().enumerate() {
            let metal: u32 = set.surface.chunks(3).map(|t| t[2] as u32).sum::<u32>() / (set.size * set.size) as u32;
            assert_eq!(metal > 128, i == STEEL_SET, "{}: metalness {metal}", set.name);
        }
    }

    /// A texel is the same size wherever it is: a step along a face of the ramp, however steep, moves along its picture by what it moves in metres.
    #[test]
    fn faces_are_mapped_flat_in_metres() {
        let ramp = level().meshes.into_iter().find(|(n, _, _)| n == "ramp_35").unwrap().2;
        // Its slope is the first quad: corners a, b along it. Distance along the slope from a to b, in metres, is the distance in the picture times the repeat.
        let (a, b) = (ramp.positions[0], ramp.positions[1]);
        let metres = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
        let (ua, ub) = (ramp.uvs[0], ramp.uvs[1]);
        let pictured = ((ub[0] - ua[0]).powi(2) + (ub[1] - ua[1]).powi(2)).sqrt() * ramp.repeat;
        assert!((metres - pictured).abs() < 0.001, "{metres} metres is {pictured} in the picture");
    }
}
