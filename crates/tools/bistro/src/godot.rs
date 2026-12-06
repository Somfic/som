//! A Godot `StandardMaterial3D`, as far as a glTF can say what it looks like.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::tscn::{self, Section};

/// A picture and, for one that three channels share, which channel (0 red to 3 alpha, 4 grey) holds the number.
#[derive(Clone)]
pub struct Picture {
    pub path: PathBuf,
    pub channel: u8,
}

pub struct Material {
    pub name: String,
    /// The albedo colour, as Godot writes it: in sRGB, with alpha.
    pub color: [f64; 4],
    pub albedo: Option<PathBuf>,
    pub metallic: f64,
    pub roughness: f64,
    pub metallic_texture: Option<Picture>,
    pub roughness_texture: Option<Picture>,
    pub normal: Option<PathBuf>,
    /// `transparency`: 0 opaque, 1 blended, 2 cut out at `cutoff`, 3 and 4 cut out too.
    pub transparency: u32,
    pub cutoff: f64,
    pub double_sided: bool,
    /// A blend mode other than mixing (the Bistro's is adding): glass, which light comes through.
    pub glass: bool,
    /// Whether it glows: at night, when the scene turns the emission of some of its materials on.
    pub emitting: bool,
    /// What it gives off where there is no picture: sRGB, black for nothing.
    pub emission: [f64; 3],
    pub emission_texture: Option<PathBuf>,
    /// In nits (candela per square metre), which Godot's physical light units give it.
    pub nits: f64,
}

/// What `res://` is: the folder the Godot project is in.
pub fn resolve(root: &Path, res: &str) -> PathBuf {
    root.join(res.strip_prefix("res://").unwrap_or(res))
}

impl Material {
    /// From the properties of a `[resource]` or `[sub_resource]` section, `files` being the paths its
    /// `ext_resource`s have by id.
    pub fn from_section(name: String, section: &Section, files: &HashMap<String, PathBuf>, night: bool) -> Material {
        let number = |key: &str, fallback: f64| section.prop(key).and_then(|v| v.trim().parse().ok()).unwrap_or(fallback);
        let file = |key: &str| -> Option<PathBuf> {
            let (_, id) = tscn::reference(section.prop(key)?)?;
            files.get(id).cloned()
        };
        let picture = |key: &str, channel: &str| file(key).map(|path| Picture { path, channel: number(channel, 0.0) as u8 });
        let color = section.prop("albedo_color").map(tscn::numbers).filter(|n| n.len() == 4).unwrap_or(vec![1.0; 4]);
        Material {
            name,
            color: [color[0], color[1], color[2], color[3]],
            albedo: file("albedo_texture"),
            metallic: number("metallic", 0.0),
            roughness: number("roughness", 1.0),
            metallic_texture: picture("metallic_texture", "metallic_texture_channel"),
            roughness_texture: picture("roughness_texture", "roughness_texture_channel"),
            normal: if section.prop("normal_enabled") == Some("true") { file("normal_texture") } else { None },
            transparency: number("transparency", 0.0) as u32,
            cutoff: number("alpha_scissor_threshold", 0.5),
            double_sided: number("cull_mode", 0.0) as u32 == 2,
            glass: number("blend_mode", 0.0) as u32 != 0,
            emitting: night || section.prop("emission_enabled") == Some("true"),
            emission: section.prop("emission").map(tscn::numbers).filter(|n| n.len() >= 3).map_or([0.0; 3], |n| [n[0], n[1], n[2]]),
            emission_texture: file("emission_texture"),
            nits: number("emission_intensity", 1000.0),
        }
    }
}

/// A `SpotLight3D` or `OmniLight3D`, as glTF's punctual lights say it.
pub struct Light {
    pub spot: bool,
    /// Linear: the light's colour times the colour of its temperature.
    pub color: [f64; 3],
    /// Candela, from the lumens Godot's physical light units give it.
    pub candela: f64,
    pub range: f64,
    /// A spot light's half angle, in radians.
    pub angle: f64,
}

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// The colour of a black body at `kelvin`, linear, by Tanner Helland's fit.
fn temperature(kelvin: f64) -> [f64; 3] {
    let t = kelvin / 100.0;
    let red = if t <= 66.0 { 255.0 } else { 329.698727446 * (t - 60.0).powf(-0.1332047592) };
    let green = if t <= 66.0 { 99.4708025861 * t.ln() - 161.1195681661 } else { 288.1221695283 * (t - 60.0).powf(-0.0755148492) };
    let blue = if t >= 66.0 { 255.0 } else if t <= 19.0 { 0.0 } else { 138.5177312231 * (t - 10.0).ln() - 305.0447927307 };
    [red, green, blue].map(|c| srgb_to_linear((c / 255.0).clamp(0.0, 1.0)))
}

impl Light {
    pub fn from_section(spot: bool, section: &Section) -> Light {
        let number = |key: &str, fallback: f64| section.prop(key).and_then(|v| v.trim().parse().ok()).unwrap_or(fallback);
        let lumens = number("light_intensity_lumens", 1000.0);
        let angle = number("spot_angle", 45.0).to_radians();
        let tint = section.prop("light_color").map(tscn::numbers).filter(|n| n.len() >= 3).map_or([1.0; 3], |n| [n[0], n[1], n[2]]);
        let kelvin = number("light_temperature", 0.0);
        let warmth = if kelvin > 0.0 { temperature(kelvin) } else { [1.0; 3] };
        Light {
            spot,
            color: [0, 1, 2].map(|i| srgb_to_linear(tint[i]) * warmth[i]),
            // A spot light's lumens are all inside its cone, a lamp's all round it.
            candela: if spot { lumens / (2.0 * std::f64::consts::PI * (1.0 - angle.cos())) } else { lumens / (4.0 * std::f64::consts::PI) },
            range: number(if spot { "spot_range" } else { "omni_range" }, 5.0),
            angle,
        }
    }
}
