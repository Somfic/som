//! Writes the scene as one glTF: every mesh moved to its place in the world and merged with the
//! others of its material, so a material is one primitive; the pictures made into PNGs beside it.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::fbx::Node;
use crate::math::{self, M4};
use crate::scene::{property, Material, Scene};
use crate::texture::{self, Kind};

/// The vertices and triangles of one material, in the world.
#[derive(Default)]
struct Primitive {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

/// One of a mesh's layers (normals, UVs, materials) and how its values are looked up.
struct Layer<'a> {
    node: &'a Node,
    by_corner: bool,
    indexed: bool,
}

impl<'a> Layer<'a> {
    fn of(geometry: &'a Node, name: &'static str, which: i64) -> Option<Layer<'a>> {
        let node = geometry.all(name).find(|l| l.int(0) == Some(which))?;
        let mapping = node.child("MappingInformationType")?.str(0)?;
        let reference = node.child("ReferenceInformationType")?.str(0)?;
        Some(Layer { node, by_corner: mapping == "ByPolygonVertex", indexed: reference != "Direct" })
    }

    /// Where in the values the corner `corner` of vertex `vertex` reads; for what isn't by corner, the vertex.
    fn at(&self, index_name: &str, corner: usize, vertex: usize) -> usize {
        let place = if self.by_corner { corner } else { vertex };
        if self.indexed {
            self.node.child(index_name).map_or(place, |i| i.ints().get(place).map_or(place, |&v| v as usize))
        } else {
            place
        }
    }
}

/// The scene's meshes, by material (`None` for what has none).
fn primitives(scene: &Scene) -> Result<BTreeMap<Option<i64>, Primitive>, String> {
    let mut out: BTreeMap<Option<i64>, Primitive> = BTreeMap::new();
    let mut memo = HashMap::new();
    for &id in &scene.order {
        let model = &scene.models[&id];
        let Some(geometry) = model.geometry.and_then(|g| scene.geometries.get(&g)) else { continue };
        let world: M4 = scene.world(id, &mut memo);
        let normal_matrix = math::normal_matrix(&world);
        let flip = math::determinant(&world) < 0.0;
        let vertices = geometry.child("Vertices").map_or(&[][..], |v| v.floats());
        let polygons = geometry.child("PolygonVertexIndex").map_or(&[][..], |v| v.ints());
        let normals = Layer::of(geometry, "LayerElementNormal", 0);
        let uvs = Layer::of(geometry, "LayerElementUV", 0);
        let slots = Layer::of(geometry, "LayerElementMaterial", 0);
        let normal_values = normals.as_ref().and_then(|l| l.node.child("Normals")).map_or(&[][..], |n| n.floats());
        let uv_values = uvs.as_ref().and_then(|l| l.node.child("UV")).map_or(&[][..], |n| n.floats());
        let slot_values = slots.as_ref().and_then(|l| l.node.child("Materials")).map_or(&[][..], |n| n.ints());
        let all_same = slots.as_ref().is_some_and(|l| l.node.child("MappingInformationType").and_then(|m| m.str(0)) == Some("AllSame"));
        let primitive_of = |polygon: usize| {
            let slot = if all_same { 0 } else { slot_values.get(polygon).copied().unwrap_or(0) as usize };
            model.materials.get(slot).copied()
        };
        let mut welded: HashMap<(Option<i64>, usize, [u32; 3], [u32; 2]), u32> = HashMap::new();
        let (mut polygon, mut first) = (0, 0);
        for (corner, &raw) in polygons.iter().enumerate() {
            if raw >= 0 {
                continue;
            }
            // The polygon from `first` to `corner`, whose last index is stored as its complement.
            let material = primitive_of(polygon);
            let target = out.entry(material).or_default();
            let mut corners = vec![];
            for c in first..=corner {
                let vertex = if polygons[c] < 0 { !polygons[c] } else { polygons[c] } as usize;
                let n = normals.as_ref().map(|l| l.at("NormalsIndex", c, vertex));
                let t = uvs.as_ref().map(|l| l.at("UVIndex", c, vertex));
                let normal = n.map_or([0.0, 1.0, 0.0], |n| [0, 1, 2].map(|k| normal_values.get(n * 3 + k).copied().unwrap_or(0.0)));
                let uv = t.map_or([0.0, 0.0], |t| [0, 1].map(|k| uv_values.get(t * 2 + k).copied().unwrap_or(0.0)));
                let key = (material, vertex, normal.map(|v| (v as f32).to_bits()), uv.map(|v| (v as f32).to_bits()));
                let index = *welded.entry(key).or_insert_with(|| {
                    let p = [0, 1, 2].map(|k| vertices[vertex * 3 + k]);
                    target.positions.push(math::point(&world, p).map(|v| v as f32));
                    target.normals.push(math::direction(&normal_matrix, normal).map(|v| v as f32));
                    target.uvs.push([uv[0] as f32, 1.0 - uv[1] as f32]);
                    (target.positions.len() - 1) as u32
                });
                corners.push(index);
            }
            for i in 1..corners.len().saturating_sub(1) {
                let tri = if flip { [corners[0], corners[i + 1], corners[i]] } else { [corners[0], corners[i], corners[i + 1]] };
                target.indices.extend(tri);
            }
            polygon += 1;
            first = corner + 1;
        }
    }
    Ok(out)
}

/// What a slot of the FBX material holds, which decides how its picture is made.
fn kind_of(slot: &str) -> Kind {
    match slot {
        "NormalMap" => Kind::Normal,
        "SpecularColor" => Kind::Data,
        _ => Kind::Colour,
    }
}

/// Makes the PNG of every picture the materials use, in `out/tex`, on every core; returns each
/// file's name there and whether it has see-through pixels, and what couldn't be made (those materials go without).
fn pictures(scene: &Scene, from: &Path, out: &Path, max: usize) -> Result<(HashMap<String, (String, bool)>, Vec<String>), String> {
    let mut wanted: BTreeMap<String, Kind> = BTreeMap::new();
    for material in scene.materials.values() {
        for (slot, id) in &material.textures {
            wanted.insert(scene.textures[id].file.clone(), kind_of(slot));
        }
    }
    fs::create_dir_all(out.join("tex")).map_err(|e| e.to_string())?;
    let jobs: Vec<(String, Kind)> = wanted.into_iter().collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let results = std::sync::Mutex::new(HashMap::new());
    let warnings = std::sync::Mutex::new(vec![]);
    std::thread::scope(|s| {
        for t in 0..threads {
            let (jobs, results, warnings) = (&jobs, &results, &warnings);
            s.spawn(move || {
                for (file, kind) in jobs.iter().skip(t).step_by(threads) {
                    let stem = Path::new(file).file_stem().map_or(String::new(), |s| s.to_string_lossy().replace(' ', "_"));
                    let done = texture::read(&from.join(file), *kind, max).and_then(|image| {
                        let (png, made) = texture::write(&image);
                        let name = format!("tex/{stem}.png");
                        fs::write(out.join(&name), png).map_err(|e| e.to_string())?;
                        Ok((name, made.translucent))
                    });
                    match done {
                        Ok(entry) => {
                            results.lock().unwrap().insert(file.clone(), entry);
                        }
                        Err(e) => warnings.lock().unwrap().push(e),
                    }
                }
            });
        }
    });
    let mut warnings = warnings.into_inner().unwrap();
    warnings.sort();
    Ok((results.into_inner().unwrap(), warnings))
}

struct Buffers {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffers {
    fn add(&mut self, data: &[u8], component: u32, count: usize, kind: &str, target: u32, bounds: Option<([f32; 3], [f32; 3])>) -> usize {
        while self.bytes.len() % 4 != 0 {
            self.bytes.push(0);
        }
        self.views.push(json!({ "buffer": 0, "byteOffset": self.bytes.len(), "byteLength": data.len(), "target": target }));
        self.bytes.extend(data);
        let mut accessor = json!({ "bufferView": self.views.len() - 1, "componentType": component, "count": count, "type": kind });
        if let Some((low, high)) = bounds {
            accessor["min"] = json!(low);
            accessor["max"] = json!(high);
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }
}

fn bytes_of<const N: usize>(values: &[[f32; N]]) -> Vec<u8> {
    values.iter().flatten().flat_map(|v| v.to_le_bytes()).collect()
}

/// What the conversion is told: how large the pictures may be, and how strongly the glowing materials glow.
pub struct Options {
    pub max_texture: usize,
    pub emissive: f64,
}

pub fn write(scene: &Scene, from: &Path, out: &Path, name: &str, options: &Options) -> Result<(), String> {
    fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let (made, warnings) = pictures(scene, from, out, options.max_texture)?;
    let primitives = primitives(scene)?;
    let mut buffers = Buffers { bytes: vec![], views: vec![], accessors: vec![] };
    let mut images: Vec<Value> = vec![];
    let mut image_ids: HashMap<String, usize> = HashMap::new();
    let mut textures: Vec<Value> = vec![];
    let mut materials: Vec<Value> = vec![];
    let mut material_ids: HashMap<i64, usize> = HashMap::new();
    let mut texture_of = |file: &str, images: &mut Vec<Value>, textures: &mut Vec<Value>| -> Option<usize> {
        let (png, _) = made.get(file)?;
        let image = *image_ids.entry(png.clone()).or_insert_with(|| {
            images.push(json!({ "uri": png }));
            images.len() - 1
        });
        textures.push(json!({ "source": image }));
        Some(textures.len() - 1)
    };
    let mut meshes = vec![];
    let mut counted = 0;
    for (key, p) in &primitives {
        let n = p.positions.len();
        let low = [0, 1, 2].map(|k| p.positions.iter().map(|v| v[k]).fold(f32::MAX, f32::min));
        let high = [0, 1, 2].map(|k| p.positions.iter().map(|v| v[k]).fold(f32::MIN, f32::max));
        let position = buffers.add(&bytes_of(&p.positions), 5126, n, "VEC3", 34962, Some((low, high)));
        let normal = buffers.add(&bytes_of(&p.normals), 5126, n, "VEC3", 34962, None);
        let uv = buffers.add(&bytes_of(&p.uvs), 5126, n, "VEC2", 34962, None);
        let index = buffers.add(&p.indices.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<_>>(), 5125, p.indices.len(), "SCALAR", 34963, None);
        let mut primitive = json!({ "attributes": { "POSITION": position, "NORMAL": normal, "TEXCOORD_0": uv }, "indices": index });
        if let Some(id) = key {
            let material = &scene.materials[id];
            let slot = *material_ids.entry(*id).or_insert_with(|| {
                materials.push(material_json(material, scene, options, &made, &mut texture_of, &mut images, &mut textures));
                materials.len() - 1
            });
            primitive["material"] = json!(slot);
        }
        counted += p.indices.len() / 3;
        meshes.push(primitive);
    }
    let gltf = json!({
        "asset": { "version": "2.0", "generator": "zeroday" },
        "extensionsUsed": ["KHR_materials_emissive_strength"],
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "name": name, "mesh": 0 }],
        "meshes": [{ "primitives": meshes }],
        "materials": materials,
        "textures": textures,
        "images": images,
        "accessors": buffers.accessors,
        "bufferViews": buffers.views,
        "buffers": [{ "uri": format!("{name}.bin"), "byteLength": buffers.bytes.len() }],
    });
    fs::write(out.join(format!("{name}.bin")), &buffers.bytes).map_err(|e| e.to_string())?;
    fs::write(out.join(format!("{name}.gltf")), serde_json::to_vec(&gltf).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    for warning in &warnings {
        eprintln!("warning: {warning}");
    }
    let all = primitives.values().flat_map(|p| p.positions.iter());
    let low = [0, 1, 2].map(|k| all.clone().map(|v| v[k]).fold(f32::MAX, f32::min));
    let high = [0, 1, 2].map(|k| all.clone().map(|v| v[k]).fold(f32::MIN, f32::max));
    println!("bounds {low:?} to {high:?}");
    println!("{counted} triangles in {} materials, {} pictures", primitives.len(), made.len());
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn material_json(
    material: &Material,
    scene: &Scene,
    options: &Options,
    made: &HashMap<String, (String, bool)>,
    texture_of: &mut impl FnMut(&str, &mut Vec<Value>, &mut Vec<Value>) -> Option<usize>,
    images: &mut Vec<Value>,
    textures: &mut Vec<Value>,
) -> Value {
    let colour = |name: &str, default: [f64; 3]| match property(material.node, name).as_deref() {
        Some([r, g, b]) => [*r, *g, *b],
        _ => default,
    };
    let slot = |name: &str| material.textures.iter().find(|(s, _)| s == name).map(|(_, id)| scene.textures[id].file.clone());
    let diffuse = colour("DiffuseColor", [1.0; 3]);
    let mut pbr = json!({ "baseColorFactor": [diffuse[0], diffuse[1], diffuse[2], 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.5 });
    let mut out = json!({ "name": material.name, "doubleSided": true });
    if let Some(file) = slot("DiffuseColor") {
        if let Some(t) = texture_of(&file, images, textures) {
            pbr["baseColorTexture"] = json!({ "index": t });
        }
        if made.get(&file).is_some_and(|(_, translucent)| *translucent) {
            out["alphaMode"] = json!("MASK");
            out["alphaCutoff"] = json!(0.5);
        }
    }
    // Red is the occlusion, green the roughness and blue the metal: the order glTF has them in.
    if let Some(file) = slot("SpecularColor") {
        if let Some(t) = texture_of(&file, images, textures) {
            pbr["metallicRoughnessTexture"] = json!({ "index": t });
            pbr["metallicFactor"] = json!(1.0);
            pbr["roughnessFactor"] = json!(1.0);
            out["occlusionTexture"] = json!({ "index": t });
        }
    }
    if let Some(file) = slot("NormalMap") {
        if let Some(t) = texture_of(&file, images, textures) {
            out["normalTexture"] = json!({ "index": t });
        }
    }
    let glow = colour("EmissiveColor", [0.0; 3]);
    if glow.iter().any(|&c| c > 0.0) {
        out["emissiveFactor"] = json!(glow);
        out["extensions"] = json!({ "KHR_materials_emissive_strength": { "emissiveStrength": options.emissive } });
        if let Some(file) = slot("EmissiveColor") {
            if let Some(t) = texture_of(&file, images, textures) {
                out["emissiveTexture"] = json!({ "index": t });
            }
        }
    }
    out["pbrMetallicRoughness"] = pbr;
    out
}
