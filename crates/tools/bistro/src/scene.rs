//! Godot's scenes as a tree of placed meshes. A `.tscn` is an instance of another scene or of a
//! `.glb` with changes to some of its nodes: where they are, whether they show, and the material
//! of each mesh, since the `.glb` files have none. Plus nodes of its own, and more instances.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use std::collections::HashSet;

use crate::glb::Glb;
use crate::godot::{self, Light, Material};
use crate::math::{self, M4};
use crate::obj::Obj;
use crate::tscn::{self, Section};

/// The mesh a node shows.
#[derive(Clone, Copy)]
pub enum MeshRef {
    /// The mesh of a `.glb`: which file, which mesh.
    Glb(usize, usize),
    Obj(usize),
}

pub struct Node {
    pub name: String,
    pub local: M4,
    pub visible: bool,
    pub children: Vec<usize>,
    pub mesh: Option<MeshRef>,
    pub light: Option<Light>,
    /// The material of each of the mesh's primitives, where the scene says.
    pub materials: HashMap<usize, usize>,
    /// A stand-in for a file that isn't read: what the scene changes in it is no loss.
    pub proxy: bool,
}

pub struct Importer {
    pub root: PathBuf,
    pub nodes: Vec<Node>,
    pub glbs: Vec<Glb>,
    pub objs: Vec<Obj>,
    pub materials: Vec<Material>,
    pub warnings: Vec<String>,
    glb_ids: HashMap<PathBuf, usize>,
    obj_ids: HashMap<PathBuf, usize>,
    /// The materials the scene makes glow at night.
    night_materials: HashSet<PathBuf>,
    material_ids: HashMap<String, usize>,
    scenes: HashMap<PathBuf, Rc<Vec<Section>>>,
    /// Where each `.glb` is, by its stem, for a `.res` mesh to be found in.
    glb_paths: HashMap<String, PathBuf>,
}

/// What an `ext_resource` of a scene is: its type and where it is.
struct External {
    kind: String,
    path: PathBuf,
}

impl Importer {
    pub fn new(root: &Path) -> Importer {
        let mut glb_paths = HashMap::new();
        let mut folders = vec![root.join("Meshes")];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|e| e == "glb") {
                    glb_paths.insert(path.file_stem().unwrap().to_string_lossy().into_owned(), path);
                }
            }
        }
        Importer {
            root: root.to_path_buf(),
            nodes: Vec::new(),
            glbs: Vec::new(),
            objs: Vec::new(),
            night_materials: HashSet::new(),
            materials: Vec::new(),
            warnings: Vec::new(),
            glb_ids: HashMap::new(),
            obj_ids: HashMap::new(),
            material_ids: HashMap::new(),
            scenes: HashMap::new(),
            glb_paths,
        }
    }

    fn new_node(&mut self, name: &str) -> usize {
        self.nodes.push(Node { name: name.to_string(), local: math::IDENTITY, visible: true, children: Vec::new(), mesh: None, light: None, materials: HashMap::new(), proxy: false });
        self.nodes.len() - 1
    }

    fn sections(&mut self, path: &Path) -> Result<Rc<Vec<Section>>, String> {
        if let Some(found) = self.scenes.get(path) {
            return Ok(found.clone());
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let sections = Rc::new(tscn::parse(&text));
        self.scenes.insert(path.to_path_buf(), sections.clone());
        Ok(sections)
    }

    fn glb(&mut self, path: &Path) -> Result<usize, String> {
        if let Some(&id) = self.glb_ids.get(path) {
            return Ok(id);
        }
        self.glbs.push(Glb::read(path)?);
        self.glb_ids.insert(path.to_path_buf(), self.glbs.len() - 1);
        Ok(self.glbs.len() - 1)
    }

    /// The nodes of a `.glb` as Godot imports them, under a root of their own.
    fn instantiate_glb(&mut self, path: &Path) -> Result<usize, String> {
        let g = self.glb(path)?;
        let root = self.new_node("Scene Root");
        for r in self.glbs[g].roots() {
            let child = self.glb_node(g, r);
            self.nodes[root].children.push(child);
        }
        Ok(root)
    }

    fn glb_node(&mut self, g: usize, i: usize) -> usize {
        let (name, local, mesh, kids) = {
            let glb = &self.glbs[g];
            (glb.name(i), glb.local(i), glb.mesh_of(i), glb.children(i))
        };
        let id = self.new_node(&name);
        self.nodes[id].local = local;
        self.nodes[id].mesh = mesh.map(|m| MeshRef::Glb(g, m));
        for k in kids {
            let child = self.glb_node(g, k);
            self.nodes[id].children.push(child);
        }
        id
    }

    fn instantiate_resource(&mut self, path: &Path) -> Result<usize, String> {
        let text = path.to_string_lossy();
        if text.contains("CollisionOcclusion") {
            // The proxies Godot draws occluders and physics from, never drawn.
            let id = self.new_node("proxy");
            self.nodes[id].visible = false;
            self.nodes[id].proxy = true;
            return Ok(id);
        }
        match path.extension().and_then(|e| e.to_str()) {
            Some("glb") => self.instantiate_glb(path),
            Some("tscn") => self.instantiate_scene(path, &[]),
            _ => {
                let id = self.new_node("other");
                self.nodes[id].visible = false;
                Ok(id)
            }
        }
    }

    /// The scene at `path`, and the root of the tree it makes. `skips` are paths of nodes (from the
    /// scene's root) that are left out with all of what's below them.
    pub fn instantiate_scene(&mut self, path: &Path, skips: &[&str]) -> Result<usize, String> {
        let sections = self.sections(path)?;
        let mut externals: HashMap<String, External> = HashMap::new();
        for s in sections.iter().filter(|s| s.kind == "ext_resource") {
            if let (Some(id), Some(kind), Some(file)) = (s.attr("id"), s.attr("type"), s.attr("path")) {
                externals.insert(id.to_string(), External { kind: kind.to_string(), path: godot::resolve(&self.root, file) });
            }
        }
        let mut root: Option<usize> = None;
        for s in sections.iter().filter(|s| s.kind == "node") {
            let name = s.attr("name").unwrap_or("").to_string();
            let parent = s.attr("parent");
            let full = match parent {
                None => String::new(),
                Some(".") => name.clone(),
                Some(p) => format!("{p}/{name}"),
            };
            if skips.iter().any(|k| full == *k || full.starts_with(&format!("{k}/"))) {
                continue;
            }
            let created = s.attr("instance").is_some() || s.attr("type").is_some();
            let id = if let Some((_, rid)) = s.attr("instance").and_then(tscn::reference) {
                let Some(external) = externals.get(rid) else {
                    self.warnings.push(format!("{}: {name} instances {rid}, which isn't there", path.display()));
                    continue;
                };
                let id = self.instantiate_resource(&external.path.clone())?;
                self.nodes[id].name = name.clone();
                id
            } else if created {
                let id = self.new_node(&name);
                match s.attr("type") {
                    Some("OmniLight3D") => self.nodes[id].light = Some(Light::from_section(false, s)),
                    Some("SpotLight3D") => self.nodes[id].light = Some(Light::from_section(true, s)),
                    _ => {}
                }
                id
            } else {
                match root.and_then(|r| self.find(r, &full)) {
                    Some(id) => id,
                    None => {
                        if !self.behind_proxy(root, &full) {
                            self.warnings.push(format!("{}: no node {full} to change", path.display()));
                        }
                        continue;
                    }
                }
            };
            self.apply(id, s, &externals, path, &sections);
            match (parent, created) {
                (None, _) => root = Some(id),
                (Some(p), true) => match root.and_then(|r| self.find(r, p)) {
                    Some(parent_id) => self.nodes[parent_id].children.push(id),
                    None => self.warnings.push(format!("{}: no node {p} for {name} to go in", path.display())),
                },
                _ => {}
            }
        }
        root.ok_or_else(|| format!("{}: no root node", path.display()))
    }

    /// Whether the node at `path` below `root` is under a proxy, which has nothing in it to be found.
    fn behind_proxy(&self, root: Option<usize>, path: &str) -> bool {
        let Some(mut at) = root else { return false };
        for part in path.split('/') {
            match self.nodes[at].children.iter().find(|&&c| self.nodes[c].name == part) {
                Some(&c) if self.nodes[c].proxy => return true,
                Some(&c) => at = c,
                None => return false,
            }
        }
        false
    }

    /// The node at `path` below `from`, `.` being `from`.
    fn find(&self, from: usize, path: &str) -> Option<usize> {
        let mut at = from;
        if path == "." {
            return Some(at);
        }
        for part in path.split('/') {
            at = *self.nodes[at].children.iter().find(|&&c| self.nodes[c].name == part)?;
        }
        Some(at)
    }

    /// What the properties of a node section change in `id`.
    fn apply(&mut self, id: usize, s: &Section, externals: &HashMap<String, External>, path: &Path, sections: &[Section]) {
        for (key, value) in &s.props {
            match key.as_str() {
                "transform" => {
                    if let Some(m) = tscn::transform(value) {
                        self.nodes[id].local = m;
                    }
                }
                "visible" => self.nodes[id].visible = value.trim() == "true",
                // Shadows only: not drawn.
                "cast_shadow" if value.trim() == "3" => self.nodes[id].visible = false,
                "mesh" => {
                    if let Some(("ExtResource", rid)) = tscn::reference(value) {
                        if let Some(ext) = externals.get(rid).filter(|e| e.kind == "ArrayMesh") {
                            let name = self.nodes[id].name.clone();
                            let path = ext.path.clone();
                            self.nodes[id].mesh = if path.extension().is_some_and(|e| e == "obj") { self.obj(&path) } else { self.extracted_mesh(&path, &name) };
                        }
                    }
                }
                _ => {
                    let Some(surface) = key.strip_prefix("surface_material_override/").and_then(|n| n.parse().ok()) else { continue };
                    if let Some(m) = self.material(value, externals, path, sections) {
                        self.nodes[id].materials.insert(surface, m);
                    }
                }
            }
        }
    }

    fn obj(&mut self, path: &Path) -> Option<MeshRef> {
        if let Some(&id) = self.obj_ids.get(path) {
            return Some(MeshRef::Obj(id));
        }
        match Obj::read(path) {
            Ok(obj) => {
                self.objs.push(obj);
                self.obj_ids.insert(path.to_path_buf(), self.objs.len() - 1);
                Some(MeshRef::Obj(self.objs.len() - 1))
            }
            Err(e) => {
                self.warnings.push(e);
                None
            }
        }
    }

    /// A `.res` mesh Godot extracted from a `.glb`, which a node of the same name in the `.glb` has too.
    fn extracted_mesh(&mut self, res: &Path, node: &str) -> Option<MeshRef> {
        let stem = res.parent()?.file_name()?.to_string_lossy().into_owned();
        let found = self.glb_paths.get(&stem).cloned().ok_or(format!("no {stem}.glb for the mesh {}", res.display()));
        let result = found.and_then(|p| self.glb(&p)).and_then(|g| {
            let i = self.glbs[g].find(node).ok_or(format!("no node {node} in {stem}.glb"))?;
            Ok(MeshRef::Glb(g, self.glbs[g].mesh_of(i).ok_or(format!("{node} in {stem}.glb has no mesh"))?))
        });
        result.map_err(|e| self.warnings.push(e)).ok()
    }

    /// The index of the material a `surface_material_override` names, read the first time.
    fn material(&mut self, value: &str, externals: &HashMap<String, External>, scene: &Path, sections: &[Section]) -> Option<usize> {
        let (kind, rid) = tscn::reference(value)?;
        let key = match kind {
            "ExtResource" => externals.get(rid)?.path.to_string_lossy().into_owned(),
            _ => format!("{}#{rid}", scene.display()),
        };
        if let Some(&id) = self.material_ids.get(&key) {
            return Some(id);
        }
        let files = |sections: &[Section], base: &Path| -> HashMap<String, PathBuf> {
            sections
                .iter()
                .filter(|s| s.kind == "ext_resource")
                .filter_map(|s| Some((s.attr("id")?.to_string(), godot::resolve(base, s.attr("path")?))))
                .collect()
        };
        let material = if kind == "ExtResource" {
            let path = &externals.get(rid)?.path;
            let sections = self.sections(path).map_err(|e| self.warnings.push(e)).ok()?;
            let section = sections.iter().find(|s| s.kind == "resource")?;
            let night = self.night_materials.contains(path);
            Material::from_section(path.file_stem()?.to_string_lossy().into_owned(), section, &files(&sections, &self.root), night)
        } else {
            let section = sections.iter().find(|s| s.kind == "sub_resource" && s.attr("id") == Some(rid))?;
            if section.attr("type") != Some("StandardMaterial3D") {
                return None;
            }
            Material::from_section(rid.to_string(), section, &files(sections, &self.root), false)
        };
        self.materials.push(material);
        self.material_ids.insert(key, self.materials.len() - 1);
        Some(self.materials.len() - 1)
    }
}

impl Importer {
    /// Makes the scene a night's: its script turns on the emission of the materials a node of the
    /// scene lists, and shows the nodes it lists as the night's lights. Call this before
    /// instantiating `main`, for the materials, and `light_up` after, for the nodes.
    pub fn night_materials(&mut self, main: &Path) -> Result<(), String> {
        let sections = self.sections(main)?;
        let Some(list) = sections.iter().find(|s| s.attr("name") == Some("UI")).and_then(|s| s.prop("emissives")) else { return Ok(()) };
        for id in list.split("ExtResource(\"").skip(1).filter_map(|p| p.split('"').next()) {
            let found = sections.iter().find(|s| s.kind == "ext_resource" && s.attr("id") == Some(id));
            if let Some(path) = found.and_then(|s| s.attr("path")) {
                self.night_materials.insert(godot::resolve(&self.root, path));
            }
        }
        Ok(())
    }

    /// Shows the nodes the scene's `night_lights` lists, which are hidden by day.
    pub fn light_up(&mut self, main: &Path, root: usize) -> Result<(), String> {
        let sections = self.sections(main)?;
        let Some(list) = sections.iter().find(|s| s.attr("name") == Some("UI")).and_then(|s| s.prop("night_lights")) else { return Ok(()) };
        for path in list.split("NodePath(\"").skip(1).filter_map(|p| p.split('"').next()) {
            match self.find(root, path.strip_prefix("../").unwrap_or(path)) {
                Some(id) => self.nodes[id].visible = true,
                None => self.warnings.push(format!("no night light {path}")),
            }
        }
        Ok(())
    }
}
