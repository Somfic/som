//! `bistro <project> <out>`: reads the Godot project of Bistro-Demo-Tweaked, which is meshes
//! (`.glb`, with no materials) placed and given materials by its scenes, and writes the level
//! as one glTF, `Bistro.gltf` in `<out>`, with its buffers and pictures beside it.

mod glb;
mod godot;
mod math;
mod obj;
mod output;
mod scene;
mod tscn;

use std::path::Path;
use std::process::ExitCode;

/// Nodes of `MainScene.tscn` that aren't the level: the controls, the sun, the sky and the sounds
/// (the sky is the demo's own), the player, and what hides the lightmap's leaks from the player:
/// boxes and planes of black, and the panes with rooms painted behind them. The night's lights stay.
const SKIPS: [&str; 13] = [
    "Light Change Utility",
    "UI",
    "WorldEnvironment",
    "FogVolume",
    "Sun",
    "Reflection Probes",
    "Audio",
    "Foliage Areas",
    "Human-For-Scale",
    "Patches/Blockers",
    "Patches/Window Panes",
    "Patches/MaterialCubeSpecular",
    "Patches/MaterialCubeAlbedo",
];

/// What a sun of 1 is in the scene, in lux: the daytime sun of the project's lighting scenarios.
const SUN_LUX: f64 = 75000.0;

fn run(project: &Path, out: &Path, sun_lux: f64, max_texture: u32) -> Result<(), String> {
    let main = project.join("MainScene.tscn");
    let mut importer = scene::Importer::new(project);
    importer.night_materials(&main)?;
    let root = importer.instantiate_scene(&main, &SKIPS)?;
    importer.light_up(&main, root)?;
    let mut writer = output::Writer::new(&importer, out, sun_lux, max_texture);
    let placed = writer.place(root);
    let pictures = writer.finish("Bistro.gltf")?;
    for warning in &importer.warnings {
        eprintln!("warning: {warning}");
    }
    println!("{placed} meshes placed, {} materials, {pictures} pictures made, {} warnings", importer.materials.len(), importer.warnings.len());
    Ok(())
}

fn usage() -> ExitCode {
    eprintln!("usage: bistro <the Godot project's folder> <the folder to write Bistro.gltf in> [--sun-lux {SUN_LUX}] [--max-texture 0]");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let (Some(project), Some(out)) = (args.get(1), args.get(2)) else { return usage() };
    let (mut sun_lux, mut max_texture) = (SUN_LUX, 0);
    let mut rest = args[3..].iter();
    while let Some(flag) = rest.next() {
        let value = rest.next().and_then(|v| v.parse::<f64>().ok());
        match (flag.as_str(), value) {
            ("--sun-lux", Some(v)) => sun_lux = v,
            ("--max-texture", Some(v)) => max_texture = v as u32,
            _ => return usage(),
        }
    }
    match run(Path::new(project), Path::new(out), sun_lux, max_texture) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
