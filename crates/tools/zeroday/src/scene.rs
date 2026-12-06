//! What the FBX says about the scene: its models in a tree with transforms, the meshes and
//! materials they hold, and the pictures the materials use. Objects are told apart by id, and
//! what holds what by the file's connections.

use std::collections::HashMap;

use crate::fbx::Node;
use crate::math::{self, M4, V3};

/// A property of an object's `Properties70` as numbers, from the fifth value on.
pub fn property(object: &Node, name: &str) -> Option<Vec<f64>> {
    let list = object.child("Properties70")?;
    let p = list.all("P").find(|p| p.str(0) == Some(name))?;
    Some((4..p.props.len()).filter_map(|i| p.float(i)).collect())
}

fn vec3(object: &Node, name: &str, default: V3) -> V3 {
    match property(object, name).as_deref() {
        Some([x, y, z]) => [*x, *y, *z],
        _ => default,
    }
}

/// The name an object is given, which the file writes as the name, a NUL and the class.
fn name_of(object: &Node) -> String {
    object.str(1).unwrap_or("").split('\0').next().unwrap_or("").to_string()
}

pub struct Model {
    pub name: String,
    pub parent: Option<i64>,
    pub local: M4,
    pub geometry: Option<i64>,
    pub materials: Vec<i64>,
    pub camera: bool,
    /// The model's own `Visibility`, which the file keeps as a number that animation can change.
    pub visible: bool,
}

pub struct Material<'a> {
    pub name: String,
    pub node: &'a Node,
    /// Which picture (a texture object's id) goes in which slot: `DiffuseColor`, `NormalMap`, …
    pub textures: Vec<(String, i64)>,
}

pub struct Texture {
    pub file: String,
    pub translation: [f64; 2],
    pub scaling: [f64; 2],
}

pub struct Scene<'a> {
    pub models: HashMap<i64, Model>,
    /// The models, in the order the file has them.
    pub order: Vec<i64>,
    pub geometries: HashMap<i64, &'a Node>,
    pub materials: HashMap<i64, Material<'a>>,
    pub textures: HashMap<i64, Texture>,
    pub up_axis: i64,
}

impl<'a> Scene<'a> {
    pub fn new(top: &'a [Node]) -> Result<Scene<'a>, String> {
        let objects = top.iter().find(|n| n.name == "Objects").ok_or("no Objects")?;
        let connections = top.iter().find(|n| n.name == "Connections").ok_or("no Connections")?;
        let mut scene = Scene {
            models: HashMap::new(),
            order: vec![],
            geometries: HashMap::new(),
            materials: HashMap::new(),
            textures: HashMap::new(),
            up_axis: 1,
        };
        if let Some(settings) = top.iter().find(|n| n.name == "GlobalSettings") {
            scene.up_axis = property(settings, "UpAxis").and_then(|v| v.first().copied()).unwrap_or(1.0) as i64;
        }
        let mut camera_attributes = vec![];
        for object in &objects.children {
            let Some(id) = object.int(0) else { continue };
            match object.name.as_str() {
                "Model" => {
                    let name = name_of(object);
                    let local = local_transform(object);
                    let visible = property(object, "Visibility").and_then(|v| v.first().copied()).is_none_or(|v| v != 0.0);
                    scene.order.push(id);
                    scene.models.insert(id, Model { name, parent: None, local, geometry: None, materials: vec![], camera: false, visible });
                }
                "Geometry" if object.str(2) == Some("Mesh") => {
                    scene.geometries.insert(id, object);
                }
                "Material" => {
                    scene.materials.insert(id, Material { name: name_of(object), node: object, textures: vec![] });
                }
                "Texture" => {
                    let file = object.child("RelativeFilename").and_then(|f| f.str(0)).unwrap_or("").replace('\\', "/");
                    let pair = |name: &str, default: f64| match property(object, name).as_deref() {
                        Some([a, b, ..]) => [*a, *b],
                        _ => [default, default],
                    };
                    scene.textures.insert(id, Texture { file, translation: pair("Translation", 0.0), scaling: pair("Scaling", 1.0) });
                }
                "NodeAttribute" if object.str(2) == Some("Camera") => camera_attributes.push(id),
                _ => {}
            }
        }
        for c in connections.all("C") {
            let (Some(kind), Some(child), Some(parent)) = (c.str(0), c.int(1), c.int(2)) else { continue };
            if kind == "OO" {
                if let Some(m) = scene.models.get_mut(&parent) {
                    if scene.geometries.contains_key(&child) {
                        m.geometry = Some(child);
                    } else if scene.materials.contains_key(&child) {
                        m.materials.push(child);
                    } else if camera_attributes.contains(&child) {
                        m.camera = true;
                    }
                }
            } else if kind == "OP" {
                if let (Some(slot), true) = (c.str(3), scene.textures.contains_key(&child)) {
                    if let Some(material) = scene.materials.get_mut(&parent) {
                        material.textures.push((slot.to_string(), child));
                    }
                }
            }
        }
        // Parents, now that every model is known.
        for c in connections.all("C") {
            let (Some("OO"), Some(child), Some(parent)) = (c.str(0), c.int(1), c.int(2)) else { continue };
            if scene.models.contains_key(&child) && scene.models.contains_key(&parent) {
                scene.models.get_mut(&child).unwrap().parent = Some(parent);
            }
        }
        Ok(scene)
    }

    /// Where a model puts what's in it, in the scene's own units.
    pub fn world(&self, id: i64, memo: &mut HashMap<i64, M4>) -> M4 {
        if let Some(m) = memo.get(&id) {
            return *m;
        }
        let model = &self.models[&id];
        let world = match model.parent {
            Some(p) => math::mul(&self.world(p, memo), &model.local),
            None => model.local,
        };
        memo.insert(id, world);
        world
    }
}

/// The matrix FBX makes of a model's translation, rotation and scale, with its pivots and offsets:
/// T · Roff · Rp · Rpre · R · Rpost⁻¹ · Rp⁻¹ · Soff · Sp · S · Sp⁻¹.
fn local_transform(model: &Node) -> M4 {
    let neg = |v: V3| v.map(|c| -c);
    let t = vec3(model, "Lcl Translation", [0.0; 3]);
    let r = vec3(model, "Lcl Rotation", [0.0; 3]);
    let s = vec3(model, "Lcl Scaling", [1.0; 3]);
    let (roff, rp) = (vec3(model, "RotationOffset", [0.0; 3]), vec3(model, "RotationPivot", [0.0; 3]));
    let (soff, sp) = (vec3(model, "ScalingOffset", [0.0; 3]), vec3(model, "ScalingPivot", [0.0; 3]));
    let (pre, post) = (vec3(model, "PreRotation", [0.0; 3]), vec3(model, "PostRotation", [0.0; 3]));
    let chain = [
        math::translation(t),
        math::translation(roff),
        math::translation(rp),
        math::rotation_xyz(pre),
        math::rotation_xyz(r),
        math::transpose(&math::rotation_xyz(post)),
        math::translation(neg(rp)),
        math::translation(soff),
        math::translation(sp),
        math::scaling(s),
        math::translation(neg(sp)),
    ];
    chain.iter().fold(math::IDENTITY, |m, next| math::mul(&m, next))
}
