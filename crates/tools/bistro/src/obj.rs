//! The few Wavefront OBJ files the project has meshes in, as triangles.

use std::collections::HashMap;
use std::path::Path;

pub struct Obj {
    pub stem: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

impl Obj {
    pub fn read(path: &Path) -> Result<Obj, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (mut v, mut vt, mut vn): (Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<[f32; 3]>) = (vec![], vec![], vec![]);
        let mut obj = Obj { stem: path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), positions: vec![], normals: vec![], uvs: vec![], indices: vec![] };
        let mut made: HashMap<(usize, usize, usize), u32> = HashMap::new();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let numbers = |words: std::str::SplitWhitespace| -> Vec<f32> { words.filter_map(|w| w.parse().ok()).collect() };
            match words.next() {
                Some("v") => if let [x, y, z, ..] = numbers(words)[..] { v.push([x, y, z]) },
                Some("vt") => if let [u, w, ..] = numbers(words)[..] { vt.push([u, w]) },
                Some("vn") => if let [x, y, z, ..] = numbers(words)[..] { vn.push([x, y, z]) },
                Some("f") => {
                    let mut corners = Vec::new();
                    for corner in words {
                        let mut parts = corner.split('/').map(|p| p.parse::<usize>().ok());
                        let (p, t, n) = (parts.next().flatten(), parts.next().flatten(), parts.next().flatten());
                        let p = p.ok_or("a face corner with no position")?;
                        let key = (p, t.unwrap_or(0), n.unwrap_or(0));
                        let index = *made.entry(key).or_insert_with(|| {
                            obj.positions.push(v[p - 1]);
                            obj.uvs.push(t.map_or([0.0; 2], |t| vt[t - 1]));
                            obj.normals.push(n.map_or([0.0, 1.0, 0.0], |n| vn[n - 1]));
                            obj.positions.len() as u32 - 1
                        });
                        corners.push(index);
                    }
                    for i in 1..corners.len().saturating_sub(1) {
                        obj.indices.extend([corners[0], corners[i], corners[i + 1]]);
                    }
                }
                _ => {}
            }
        }
        Ok(obj)
    }

    /// The vertex data and indices as a buffer's bytes: positions, normals, texture coordinates, indices.
    pub fn bytes(&self) -> Vec<u8> {
        let floats = self.positions.iter().flatten().chain(self.normals.iter().flatten()).chain(self.uvs.iter().flatten());
        floats.flat_map(|f| f.to_le_bytes()).chain(self.indices.iter().flat_map(|i| i.to_le_bytes())).collect()
    }
}
