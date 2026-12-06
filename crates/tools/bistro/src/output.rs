//! Writes what the importer found as one glTF: every placed mesh a node with its world matrix,
//! the accessors of the `.glb` files it's from left in their own buffers, the materials in glTF's
//! terms, and the pictures they use converted to what the loader reads (PNG and JPEG).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};

use crate::godot::Picture;
use crate::math::{self, M4};
use crate::scene::{Importer, MeshRef};

/// A picture to make in the output folder.
enum Job {
    /// A PNG or JPEG, as it is.
    Copy { src: PathBuf, dst: PathBuf },
    /// Something `magick` reads and the loader doesn't (DDS, TGA), or a picture to make smaller.
    Convert { src: PathBuf, dst: PathBuf, max: u32 },
    /// Roughness in green and metal in blue, from the pictures Godot keeps them in apart. A
    /// missing one is white, which leaves all of the material's number.
    MetalRough { rough: Option<Picture>, metal: Option<Picture>, dst: PathBuf },
}

pub struct Writer<'a> {
    imp: &'a Importer,
    out: PathBuf,
    accessors: Vec<Value>,
    accessor_ids: HashMap<(usize, usize), usize>,
    views: Vec<Value>,
    view_ids: HashMap<(usize, usize), usize>,
    buffers: Vec<Value>,
    buffer_ids: HashMap<usize, usize>,
    meshes: Vec<Value>,
    mesh_ids: HashMap<(usize, usize, Vec<Option<usize>>), usize>,
    materials: Vec<Value>,
    material_ids: HashMap<usize, usize>,
    textures: Vec<Value>,
    images: Vec<Value>,
    image_ids: HashMap<String, usize>,
    jobs: Vec<Job>,
    nodes: Vec<Value>,
    glass: bool,
    /// What a sun of 1 is, in lux: the lights and glowing materials are written as fractions of it.
    sun_lux: f64,
    /// The most pixels across a picture is left with, 0 for as it is.
    max_texture: u32,
    lights: Vec<Value>,
    /// Buffers made here, for the meshes not from a `.glb`.
    extra: Vec<(String, Vec<u8>)>,
    obj_meshes: HashMap<(usize, Option<usize>), usize>,
    emissive: bool,
}

/// The attributes the loader draws by; the vertex colours and second coordinates Godot ignores for these materials.
const ATTRIBUTES: [&str; 3] = ["POSITION", "NORMAL", "TEXCOORD_0"];

fn linear(srgb: f64) -> f64 {
    if srgb <= 0.04045 { srgb / 12.92 } else { ((srgb + 0.055) / 1.055).powf(2.4) }
}

impl<'a> Writer<'a> {
    pub fn new(imp: &'a Importer, out: &Path, sun_lux: f64, max_texture: u32) -> Writer<'a> {
        Writer {
            imp,
            out: out.to_path_buf(),
            accessors: vec![],
            accessor_ids: HashMap::new(),
            views: vec![],
            view_ids: HashMap::new(),
            buffers: vec![],
            buffer_ids: HashMap::new(),
            meshes: vec![],
            mesh_ids: HashMap::new(),
            materials: vec![],
            material_ids: HashMap::new(),
            textures: vec![],
            images: vec![],
            image_ids: HashMap::new(),
            jobs: vec![],
            nodes: vec![],
            glass: false,
            sun_lux,
            max_texture,
            lights: vec![],
            extra: vec![],
            obj_meshes: HashMap::new(),
            emissive: false,
        }
    }

    /// Places everything below `root`, and returns how many meshes that made nodes of.
    pub fn place(&mut self, root: usize) -> usize {
        self.walk(root, math::IDENTITY);
        self.nodes.len()
    }

    fn walk(&mut self, id: usize, parent: M4) {
        let node = &self.imp.nodes[id];
        if !node.visible {
            return;
        }
        let world = math::mul(&parent, &node.local);
        let mesh = match node.mesh {
            Some(MeshRef::Glb(g, m)) => {
                let materials: Vec<Option<usize>> = (0..self.imp.glbs[g].primitives(m)).map(|i| node.materials.get(&i).copied()).collect();
                self.mesh(g, m, materials)
            }
            Some(MeshRef::Obj(o)) => Some(self.obj_mesh(o, node.materials.get(&0).copied())),
            None => None,
        };
        if let Some(mesh) = mesh {
            let mut entry = json!({ "name": node.name, "mesh": mesh });
            if !math::is_identity(&world) {
                entry["matrix"] = json!(math::to_columns(&world));
            }
            self.nodes.push(entry);
        }
        if let Some(light) = &node.light {
            let mut source = json!({
                "type": if light.spot { "spot" } else { "point" },
                "color": light.color,
                "intensity": light.candela / self.sun_lux,
                "range": light.range,
            });
            if light.spot {
                source["spot"] = json!({ "innerConeAngle": 0.0, "outerConeAngle": light.angle.min(std::f64::consts::FRAC_PI_2 - 1e-3) });
            }
            self.lights.push(source);
            let mut entry = json!({ "name": node.name, "extensions": { "KHR_lights_punctual": { "light": self.lights.len() - 1 } } });
            if !math::is_identity(&world) {
                entry["matrix"] = json!(math::to_columns(&world));
            }
            self.nodes.push(entry);
        }
        for &child in &node.children {
            self.walk(child, world);
        }
    }

    /// An OBJ's triangles as a mesh with one material, its vertex data in a buffer of its own.
    fn obj_mesh(&mut self, o: usize, material: Option<usize>) -> usize {
        if let Some(&id) = self.obj_meshes.get(&(o, material)) {
            return id;
        }
        let obj = &self.imp.objs[o];
        let (n, count) = (obj.positions.len(), obj.indices.len());
        let buffer = self.buffers.len();
        let uri = format!("{}.bin", obj.stem);
        self.extra.push((uri.clone(), obj.bytes()));
        self.buffers.push(json!({ "uri": uri, "byteLength": obj.bytes().len() }));
        let (first, last) = (self.views.len(), self.accessors.len());
        for (offset, length) in [(0, n * 12), (n * 12, n * 12), (n * 24, n * 8), (n * 32, count * 4)] {
            self.views.push(json!({ "buffer": buffer, "byteOffset": offset, "byteLength": length }));
        }
        let low = (0..3).map(|k| obj.positions.iter().map(|p| p[k]).fold(f32::MAX, f32::min)).collect::<Vec<_>>();
        let high = (0..3).map(|k| obj.positions.iter().map(|p| p[k]).fold(f32::MIN, f32::max)).collect::<Vec<_>>();
        self.accessors.push(json!({ "bufferView": first, "componentType": 5126, "count": n, "type": "VEC3", "min": low, "max": high }));
        self.accessors.push(json!({ "bufferView": first + 1, "componentType": 5126, "count": n, "type": "VEC3" }));
        self.accessors.push(json!({ "bufferView": first + 2, "componentType": 5126, "count": n, "type": "VEC2" }));
        self.accessors.push(json!({ "bufferView": first + 3, "componentType": 5125, "count": count, "type": "SCALAR" }));
        let mut primitive = json!({ "attributes": { "POSITION": last, "NORMAL": last + 1, "TEXCOORD_0": last + 2 }, "indices": last + 3 });
        if let Some(material) = material {
            primitive["material"] = json!(self.material(material));
        }
        self.meshes.push(json!({ "primitives": [primitive] }));
        self.obj_meshes.insert((o, material), self.meshes.len() - 1);
        self.meshes.len() - 1
    }

    fn buffer(&mut self, g: usize) -> usize {
        if let Some(&id) = self.buffer_ids.get(&g) {
            return id;
        }
        let glb = &self.imp.glbs[g];
        let uri = format!("{}.bin", glb.stem);
        self.buffers.push(json!({ "uri": uri, "byteLength": glb.buffer().len() }));
        self.buffer_ids.insert(g, self.buffers.len() - 1);
        self.buffers.len() - 1
    }

    fn view(&mut self, g: usize, v: usize) -> usize {
        if let Some(&id) = self.view_ids.get(&(g, v)) {
            return id;
        }
        let mut view = self.imp.glbs[g].json["bufferViews"][v].clone();
        view["buffer"] = json!(self.buffer(g));
        self.views.push(view);
        self.view_ids.insert((g, v), self.views.len() - 1);
        self.views.len() - 1
    }

    fn accessor(&mut self, g: usize, a: usize) -> usize {
        if let Some(&id) = self.accessor_ids.get(&(g, a)) {
            return id;
        }
        let mut accessor = self.imp.glbs[g].json["accessors"][a].clone();
        if let Some(v) = accessor["bufferView"].as_u64() {
            accessor["bufferView"] = json!(self.view(g, v as usize));
        }
        self.accessors.push(accessor);
        self.accessor_ids.insert((g, a), self.accessors.len() - 1);
        self.accessors.len() - 1
    }

    /// The mesh `m` of glb `g` with the given materials, one for each primitive.
    fn mesh(&mut self, g: usize, m: usize, materials: Vec<Option<usize>>) -> Option<usize> {
        let key = (g, m, materials);
        if let Some(&id) = self.mesh_ids.get(&key) {
            return Some(id);
        }
        let primitives = self.imp.glbs[g].json["meshes"][m]["primitives"].as_array()?.clone();
        let mut out = Vec::new();
        for (i, primitive) in primitives.iter().enumerate() {
            let mut attributes = serde_json::Map::new();
            for name in ATTRIBUTES {
                if let Some(a) = primitive["attributes"][name].as_u64() {
                    attributes.insert(name.to_string(), json!(self.accessor(g, a as usize)));
                }
            }
            if !attributes.contains_key("POSITION") {
                continue;
            }
            let mut entry = json!({ "attributes": attributes });
            if let Some(a) = primitive["indices"].as_u64() {
                entry["indices"] = json!(self.accessor(g, a as usize));
            }
            if let Some(mode) = primitive["mode"].as_u64() {
                entry["mode"] = json!(mode);
            }
            if let Some(material) = key.2[i] {
                entry["material"] = json!(self.material(material));
            }
            out.push(entry);
        }
        if out.is_empty() {
            return None;
        }
        self.meshes.push(json!({ "primitives": out }));
        self.mesh_ids.insert(key, self.meshes.len() - 1);
        Some(self.meshes.len() - 1)
    }

    /// The glTF texture of a picture file, made the first time.
    fn texture(&mut self, src: &Path) -> usize {
        let folder = src.parent().and_then(Path::file_name).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        let stem = src.file_stem().unwrap_or_default().to_string_lossy();
        let max = self.max_texture;
        // What the loader reads is copied as it is, unless it's to be made smaller.
        let (extension, plain) = match src.extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
            Some("png") => ("png", true),
            Some("jpg" | "jpeg") => ("jpg", true),
            // Colours without an alpha channel are smaller and quicker to read as JPEG.
            Some("dds") if opaque_dds(src) => ("jpg", false),
            _ => ("png", false),
        };
        let name = format!("textures/{folder}_{stem}.{extension}");
        if !self.image_ids.contains_key(&name) {
            let (src, dst) = (src.to_path_buf(), self.out.join(&name));
            self.jobs.push(if plain && max == 0 { Job::Copy { src, dst } } else { Job::Convert { src, dst, max } });
        }
        self.image(name)
    }

    fn image(&mut self, name: String) -> usize {
        let id = match self.image_ids.get(&name) {
            Some(&id) => id,
            None => {
                self.images.push(json!({ "uri": name }));
                self.image_ids.insert(name, self.images.len() - 1);
                self.images.len() - 1
            }
        };
        if self.textures.len() <= id {
            self.textures.push(json!({ "source": id, "sampler": 0 }));
        }
        id
    }

    fn material(&mut self, id: usize) -> usize {
        if let Some(&out) = self.material_ids.get(&id) {
            return out;
        }
        let m = &self.imp.materials[id];
        // Godot's glass adds the light of its surface to what is behind it, so what's behind is not darkened; transmission tints what goes
        // through by the base colour, so for the glass that is white (and the picture, a pattern of what it adds, isn't used).
        let colour = if m.glass { [1.0, 1.0, 1.0, 1.0] } else { [linear(m.color[0]), linear(m.color[1]), linear(m.color[2]), m.color[3]] };
        let mut pbr = json!({
            "baseColorFactor": colour,
            "metallicFactor": if m.glass { 0.0 } else { m.metallic },
            "roughnessFactor": m.roughness,
        });
        if let Some(path) = m.albedo.as_ref().filter(|_| !m.glass) {
            pbr["baseColorTexture"] = json!({ "index": self.texture(path) });
        }
        if m.metallic_texture.is_some() || m.roughness_texture.is_some() {
            let name = format!("textures/{}_metal_rough.png", m.name);
            self.jobs.push(Job::MetalRough { rough: m.roughness_texture.clone(), metal: m.metallic_texture.clone(), dst: self.out.join(&name) });
            pbr["metallicRoughnessTexture"] = json!({ "index": self.image(name) });
        }
        let mut material = json!({ "name": m.name, "pbrMetallicRoughness": pbr });
        if let Some(path) = &m.normal {
            material["normalTexture"] = json!({ "index": self.texture(path) });
        }
        match m.transparency {
            1 | 4 => material["alphaMode"] = json!("BLEND"),
            2 | 3 => {
                material["alphaMode"] = json!("MASK");
                material["alphaCutoff"] = json!(if m.transparency == 3 { 0.5 } else { m.cutoff });
            }
            _ => {}
        }
        if m.double_sided {
            material["doubleSided"] = json!(true);
        }
        if m.glass {
            material["extensions"] = json!({ "KHR_materials_transmission": { "transmissionFactor": 1.0 } });
            self.glass = true;
        }
        if m.emitting {
            // Godot adds the colour to the picture; here the picture is tinted by the colour, white if it has none.
            let colour = if m.emission.iter().any(|&c| c > 0.0) { m.emission.map(linear) } else { [1.0; 3] };
            material["emissiveFactor"] = json!(colour);
            if let Some(path) = &m.emission_texture {
                material["emissiveTexture"] = json!({ "index": self.texture(path) });
            }
            material["extensions"]["KHR_materials_emissive_strength"] = json!({ "emissiveStrength": m.nits / self.sun_lux });
            self.emissive = true;
        }
        self.materials.push(material);
        self.material_ids.insert(id, self.materials.len() - 1);
        self.materials.len() - 1
    }

    /// Writes the glTF, the buffers it points into and the pictures, and says how many pictures were made.
    pub fn finish(self, name: &str) -> Result<usize, String> {
        let fail = |what: &str, e: std::io::Error| format!("{what}: {e}");
        std::fs::create_dir_all(self.out.join("textures")).map_err(|e| fail("textures folder", e))?;
        for (&g, &b) in &self.buffer_ids {
            let uri = self.buffers[b]["uri"].as_str().unwrap();
            std::fs::write(self.out.join(uri), self.imp.glbs[g].buffer()).map_err(|e| fail(uri, e))?;
        }
        for (uri, bytes) in &self.extra {
            std::fs::write(self.out.join(uri), bytes).map_err(|e| fail(uri, e))?;
        }
        let made = run_jobs(&self.jobs)?;
        let mut doc = json!({
            "asset": { "version": "2.0", "generator": "som-bistro" },
            "scene": 0,
            "scenes": [{ "nodes": (0..self.nodes.len()).collect::<Vec<_>>() }],
            "nodes": self.nodes,
            "meshes": self.meshes,
            "materials": self.materials,
            "textures": self.textures,
            "images": self.images,
            "samplers": [{ "magFilter": 9729, "minFilter": 9987, "wrapS": 10497, "wrapT": 10497 }],
            "accessors": self.accessors,
            "bufferViews": self.views,
            "buffers": self.buffers,
        });
        let mut used = Vec::new();
        if self.glass {
            used.push("KHR_materials_transmission");
        }
        if self.emissive {
            used.push("KHR_materials_emissive_strength");
        }
        if !self.lights.is_empty() {
            used.push("KHR_lights_punctual");
            doc["extensions"] = json!({ "KHR_lights_punctual": { "lights": self.lights } });
        }
        doc["extensionsUsed"] = json!(used);
        let text = serde_json::to_vec(&doc).map_err(|e| e.to_string())?;
        std::fs::write(self.out.join(name), text).map_err(|e| fail(name, e))?;
        Ok(made)
    }
}

/// Whether a DDS file is DXT1: colours with no alpha.
fn opaque_dds(path: &Path) -> bool {
    std::fs::read(path).map(|b| b.get(84..88) == Some(b"DXT1")).unwrap_or(false)
}

/// Does the jobs whose picture isn't there yet, as many at a time as there are cores. Says how many were made.
fn run_jobs(jobs: &[Job]) -> Result<usize, String> {
    let todo: Vec<&Job> = jobs
        .iter()
        .filter(|j| match j {
            Job::Copy { dst, .. } | Job::Convert { dst, .. } | Job::MetalRough { dst, .. } => !dst.exists(),
        })
        .collect();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let errors = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(job) = todo.get(i) else { break };
                    if let Err(e) = run(job) {
                        errors.lock().unwrap().push(e);
                    }
                }
            });
        }
    });
    match errors.into_inner().unwrap().first() {
        Some(e) => Err(e.clone()),
        None => Ok(todo.len()),
    }
}

fn magick(args: &[String], dst: &Path) -> Result<(), String> {
    let status = Command::new("magick").args(args).arg(dst).output().map_err(|e| format!("magick: {e} (ImageMagick is needed for the DDS and TGA pictures)"))?;
    if !status.status.success() {
        let _ = std::fs::remove_file(dst);
        return Err(format!("magick {} failed: {}", dst.display(), String::from_utf8_lossy(&status.stderr)));
    }
    Ok(())
}

fn run(job: &Job) -> Result<(), String> {
    match job {
        Job::Copy { src, dst } => std::fs::copy(src, dst).map(|_| ()).map_err(|e| format!("{}: {e}", src.display())),
        Job::Convert { src, dst, max } => {
            let mut args = vec![format!("{}[0]", src.display()), "-quality".into(), "95".into()];
            if *max > 0 {
                args.extend(["-resize".to_string(), format!("{max}x{max}>")]);
            }
            magick(&args, dst)
        }
        Job::MetalRough { rough, metal, dst } => {
            let reference = rough.as_ref().or(metal.as_ref()).ok_or("no picture")?;
            let probe = Command::new("magick").args(["identify", "-format", "%wx%h"]).arg(format!("{}[0]", reference.path.display())).output().map_err(|e| e.to_string())?;
            let size = String::from_utf8_lossy(&probe.stdout).into_owned();
            let channel = |p: &Option<Picture>| -> Vec<String> {
                let mut args: Vec<String> = vec!["(".into()];
                match p {
                    Some(p) => {
                        args.extend([format!("{}[0]", p.path.display()), "-resize".into(), format!("{size}!")]);
                        match ["R", "G", "B", "A"].get(p.channel as usize) {
                            Some(c) => args.extend(["-channel".into(), c.to_string(), "-separate".into(), "+channel".into()]),
                            None => args.extend(["-colorspace".into(), "Gray".into()]),
                        }
                    }
                    None => args.extend(["-size".into(), size.clone(), "xc:white".into()]),
                }
                args.push(")".into());
                args
            };
            let mut args: Vec<String> = ["(", "-size"].map(String::from).into();
            args.extend([size.clone(), "xc:black".into(), ")".into()]);
            args.extend(channel(rough));
            args.extend(channel(metal));
            args.extend(["-set", "colorspace", "sRGB", "-combine"].map(String::from));
            magick(&args, dst)
        }
    }
}
