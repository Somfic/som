//! `zeroday <scene.fbx> <out folder>`: converts one of the Zero-Day scenes of NVIDIA's ORCA
//! archive (an FBX of meshes, and DDS pictures beside it) into a glTF the sponza example loads.

mod fbx;
mod math;
mod output;
mod scene;
mod stats;
mod texture;

use std::path::Path;
use std::process::ExitCode;

/// How strongly a glowing material glows, as a multiple of its colour: the scene's lights are
/// all emissive triangles, which want to be seen next to a sun of 1.
const EMISSIVE: f64 = 20.0;

fn run(file: &Path, out: &Path, options: &output::Options) -> Result<(), String> {
    let (_, nodes) = fbx::read(file)?;
    let scene = scene::Scene::new(&nodes)?;
    let name = file.file_stem().map_or("scene".into(), |s| s.to_string_lossy().into_owned());
    output::write(&scene, file.parent().unwrap_or(Path::new(".")), out, &name, options)
}

fn usage() -> ExitCode {
    eprintln!("usage: zeroday <scene.fbx> <the folder to write the glTF in> [--max-texture 1024] [--emissive {EMISSIVE}]");
    eprintln!("       zeroday stats <scene.fbx>");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("stats") {
        let Some(file) = args.get(2) else { return usage() };
        return match fbx::read(Path::new(file)).and_then(|(_, nodes)| scene::Scene::new(&nodes).map(|s| { stats::print(&s); stats::triangles(&s); stats::by_group(&s) })) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        };
    }
    let (Some(file), Some(out)) = (args.get(1), args.get(2)) else { return usage() };
    let mut options = output::Options { max_texture: 1024, emissive: EMISSIVE };
    let mut rest = args[3..].iter();
    while let Some(flag) = rest.next() {
        let value = rest.next().and_then(|v| v.parse::<f64>().ok());
        match (flag.as_str(), value) {
            ("--max-texture", Some(v)) => options.max_texture = v as usize,
            ("--emissive", Some(v)) => options.emissive = v,
            _ => return usage(),
        }
    }
    match run(Path::new(file), Path::new(out), &options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
