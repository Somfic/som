//! `zeroday stats <fbx>`: what the scene holds, to decide how to convert it.

use std::collections::BTreeMap;

use crate::math;
use crate::scene::{property, Scene};

pub fn print(scene: &Scene) {
    println!("up axis {}, {} models, {} meshes, {} materials, {} textures", scene.up_axis, scene.models.len(), scene.geometries.len(), scene.materials.len(), scene.textures.len());
    let mut slots: BTreeMap<&str, usize> = BTreeMap::new();
    for m in scene.materials.values() {
        for (slot, _) in &m.textures {
            *slots.entry(slot).or_default() += 1;
        }
    }
    println!("texture slots: {slots:?}");
    let moved = scene.textures.values().filter(|t| t.translation != [0.0; 2] || t.scaling != [1.0; 2]).count();
    println!("textures with a transform: {moved}");
    for t in scene.textures.values().filter(|t| t.translation != [0.0; 2] || t.scaling != [1.0; 2]).take(5) {
        println!("  {} t {:?} s {:?}", t.file, t.translation, t.scaling);
    }
    let mut properties: BTreeMap<String, usize> = BTreeMap::new();
    let mut emissive = 0;
    for m in scene.materials.values() {
        if let Some(list) = m.node.child("Properties70") {
            for p in list.all("P") {
                *properties.entry(p.str(0).unwrap_or("").to_string()).or_default() += 1;
            }
        }
        let glow = ["Emissive", "EmissiveColor", "EmissiveFactor"].iter().filter_map(|n| property(m.node, n)).any(|v| v.iter().any(|&c| c > 0.0));
        if glow {
            emissive += 1;
            if emissive <= 6 {
                println!("  glows: {} {:?} {:?} {:?}", m.name, property(m.node, "Emissive"), property(m.node, "EmissiveColor"), property(m.node, "EmissiveFactor"));
            }
        }
    }
    println!("materials that glow: {emissive}; material properties: {properties:?}");
    let multi = scene.models.values().filter(|m| m.materials.len() > 1).count();
    let none = scene.models.values().filter(|m| m.geometry.is_some() && m.materials.is_empty()).count();
    println!("models with several materials: {multi}, a mesh and no material: {none}");
    let mut memo = Default::default();
    for (&id, m) in &scene.models {
        if m.camera {
            let w = scene.world(id, &mut memo);
            println!("camera {}: at {:?}; x axis {:?}; -z axis {:?}", m.name, math::point(&w, [0.0; 3]), math::point(&w, [1.0, 0.0, 0.0]), math::point(&w, [0.0, 0.0, -1.0]));
        }
    }
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for m in scene.models.values() {
        let kind = if m.geometry.is_some() { "mesh" } else { "empty" };
        *counts.entry(kind.into()).or_default() += 1;
    }
    println!("{counts:?}");
}

/// The triangles the meshes hold, and how often a mesh is used.
pub fn triangles(scene: &Scene) {
    let (mut corners, mut polygons) = (0usize, 0usize);
    for g in scene.geometries.values() {
        let list = g.child("PolygonVertexIndex").map_or(&[][..], |v| v.ints());
        corners += list.len();
        polygons += list.iter().filter(|&&i| i < 0).count();
    }
    let uses: usize = scene.models.values().filter(|m| m.geometry.is_some()).count();
    println!("{} meshes used by {uses} models: {corners} corners, {polygons} polygons, {} triangles", scene.geometries.len(), corners - 2 * polygons);
}

/// Triangles by the model two levels below the root, with how many of the models are visible.
pub fn by_group(scene: &Scene) {
    let mut groups: std::collections::BTreeMap<String, (usize, usize, usize)> = Default::default();
    for (&id, m) in &scene.models {
        let Some(g) = m.geometry.and_then(|g| scene.geometries.get(&g)) else { continue };
        let tris = g.child("PolygonVertexIndex").map_or(0, |v| v.ints().iter().filter(|&&i| i < 0).count());
        let mut chain = vec![id];
        while let Some(p) = scene.models[chain.last().unwrap()].parent {
            chain.push(p);
        }
        chain.reverse();
        let label: Vec<&str> = chain.iter().take(3).map(|c| scene.models[c].name.as_str()).collect();
        let hidden = !m.visible;
        let e = groups.entry(label.join(" / ")).or_default();
        e.0 += tris;
        e.1 += 1;
        e.2 += hidden as usize;
    }
    let mut sorted: Vec<_> = groups.into_iter().collect();
    sorted.sort_by_key(|(_, v)| std::cmp::Reverse(v.0));
    for (name, (tris, models, hidden)) in sorted.iter().take(25) {
        println!("{tris:>9} triangles, {models:>5} models ({hidden} hidden): {name}");
    }
}
