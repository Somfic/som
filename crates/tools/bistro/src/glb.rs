//! The `.glb` files the Godot project's meshes are in: their node trees and meshes, as Godot's
//! importer names them, and the bytes of their buffers.

use std::ops::Range;
use std::path::Path;

use serde_json::Value;

use crate::math::{self, M4};

pub struct Glb {
    /// The file's name without its ending: what a Godot `.res` mesh extracted from it is in a folder of.
    pub stem: String,
    pub json: Value,
    bytes: Vec<u8>,
    bin: Range<usize>,
}

impl Glb {
    pub fn read(path: &Path) -> Result<Glb, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let word = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
        if bytes.get(..4) != Some(b"glTF") {
            return Err(format!("{}: not a glb", path.display()));
        }
        let (mut at, mut json, mut bin) = (12, None, 0..0);
        while let (Some(length), Some(kind)) = (word(at), word(at + 4)) {
            let body = at + 8..at + 8 + length;
            if body.end > bytes.len() {
                return Err(format!("{}: a chunk runs past the end", path.display()));
            }
            match kind {
                0x4E4F534A => json = Some(serde_json::from_slice(&bytes[body.clone()]).map_err(|e| format!("{}: {e}", path.display()))?),
                0x004E4942 => bin = body.clone(),
                _ => {}
            }
            at = (body.end + 3) / 4 * 4;
        }
        let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        Ok(Glb { stem, json: json.ok_or_else(|| format!("{}: no JSON chunk", path.display()))?, bytes, bin })
    }

    pub fn buffer(&self) -> &[u8] {
        &self.bytes[self.bin.clone()]
    }

    fn node(&self, i: usize) -> &Value {
        &self.json["nodes"][i]
    }

    /// The nodes of the default scene.
    pub fn roots(&self) -> Vec<usize> {
        let scene = self.json["scene"].as_u64().unwrap_or(0) as usize;
        indices(&self.json["scenes"][scene]["nodes"])
    }

    pub fn children(&self, i: usize) -> Vec<usize> {
        indices(&self.node(i)["children"])
    }

    pub fn mesh_of(&self, i: usize) -> Option<usize> {
        self.node(i)["mesh"].as_u64().map(|m| m as usize)
    }

    pub fn primitives(&self, mesh: usize) -> usize {
        self.json["meshes"][mesh]["primitives"].as_array().map_or(0, Vec::len)
    }

    /// The name Godot gives the node: some characters can't be in one.
    pub fn name(&self, i: usize) -> String {
        let name = self.node(i)["name"].as_str().unwrap_or("");
        let name: String = name.chars().map(|c| if ".:@/\"%".contains(c) { '_' } else { c }).collect();
        if name.is_empty() { "Node".to_string() } else { name }
    }

    pub fn local(&self, i: usize) -> M4 {
        let node = self.node(i);
        let floats = |key: &str| -> Vec<f64> { node[key].as_array().map_or(Vec::new(), |a| a.iter().filter_map(Value::as_f64).collect()) };
        let matrix = floats("matrix");
        if matrix.len() == 16 {
            return math::from_columns(&matrix);
        }
        let (t, q, s) = (floats("translation"), floats("rotation"), floats("scale"));
        math::from_trs(
            if t.len() == 3 { [t[0], t[1], t[2]] } else { [0.0; 3] },
            if q.len() == 4 { [q[0], q[1], q[2], q[3]] } else { [0.0, 0.0, 0.0, 1.0] },
            if s.len() == 3 { [s[0], s[1], s[2]] } else { [1.0; 3] },
        )
    }

    /// Some node called `name`, anywhere in the file.
    pub fn find(&self, name: &str) -> Option<usize> {
        let count = self.json["nodes"].as_array().map_or(0, Vec::len);
        (0..count).find(|&i| self.name(i) == name)
    }
}

fn indices(value: &Value) -> Vec<usize> {
    value.as_array().map_or(Vec::new(), |a| a.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect())
}
