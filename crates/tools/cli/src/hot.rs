//! `som run --hot`: the program runs, and each time a file of it is saved, it's checked again and
//! the shaders whose source changed are swapped in while it goes on. This says `compiled: shade`
//! once it has written one, and the program says `swapped in main.shade` once it has read it.
//! What's swapped is written into the folder `$SOM_HOT` names, which the program built with
//! `Options::hot` reads (see `som_codegen::HOT_VAR`): `<shader>.wgsl`, then the count of swaps so
//! far into `generation`.
//!
//! Only a shader's source is swapped. One whose uniforms, inputs or outputs changed needs what
//! the CPU gives it to change too, and the program has to be built again for that: it's said,
//! and left as it is. So does a change to code the CPU runs, which isn't swapped at all.

use crate::ui;
use som_base::{Diagnostic, message, msg};
use som_driver::Checked;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitCode};
use std::time::{Duration, SystemTime};

/// How often the files are looked at, and the program asked whether it's still running.
const EVERY: Duration = Duration::from_millis(50);

/// What it watches and what it has swapped in so far.
struct Watch {
    /// Each file of the program, its packages' and std's, and when it was last changed.
    files: HashMap<PathBuf, Option<SystemTime>>,
    /// Each shader by the name it's swapped by: what the CPU gives it, which it has to keep,
    /// and its source as the program has it now.
    shaders: BTreeMap<String, (String, String)>,
    /// The folder the swapped sources are written into.
    dir: PathBuf,
    /// How many times shaders were swapped.
    generation: u64,
}

/// Runs `command`, the program built from `checked` with `Options::hot`, and swaps its shaders
/// as its files are saved, until it ends: `again` checks it as they are then, or gives what's wrong.
/// `started` is told once it runs. `output` is where it's built to, beside which the swapped sources go.
pub(crate) fn run(
    checked: Checked,
    mut command: std::process::Command,
    output: &Path,
    started: impl FnOnce(),
    mut again: impl FnMut() -> Result<Checked, Vec<Diagnostic>>,
) -> ExitCode {
    let dir = output.with_file_name("hot");
    // What an earlier run swapped in isn't this build's.
    let _ = std::fs::remove_dir_all(&dir);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        ui::error(msg!["could not create ", message::path(dir.display()), format!(": {e}")]);
        return ExitCode::FAILURE;
    }
    let mut child = match command.env(som_driver::HOT_VAR, &dir).spawn() {
        Ok(child) => child,
        Err(e) => {
            ui::error(format!("could not start the program: {e}"));
            return ExitCode::FAILURE;
        }
    };
    started();
    let mut watch = Watch { files: HashMap::new(), shaders: BTreeMap::new(), dir, generation: 0 };
    watch.files = files(&checked);
    watch.shaders = (checked.shaders.iter())
        .map(|s| (s.hot.clone(), (interface(&s.wgsl), s.wgsl.clone())))
        .collect();
    ui::success(
        "watching",
        msg![format!("{} files; ", watch.files.len()), "a saved shader is swapped in as the program runs"],
    );
    drop(checked);
    loop {
        if let Some(code) = ended(&mut child) {
            return code;
        }
        std::thread::sleep(EVERY);
        if !watch.changed() {
            continue;
        }
        // An editor can write a file in steps.
        std::thread::sleep(Duration::from_millis(50));
        watch.changed();
        let checked = match again() {
            Ok(checked) => checked,
            Err(said) => {
                said.iter().for_each(ui::diagnostic);
                continue;
            }
        };
        watch.files = files(&checked);
        watch.swap(&checked);
    }
}

/// The program's exit code, if it has ended.
fn ended(child: &mut Child) -> Option<ExitCode> {
    match child.try_wait() {
        Ok(Some(status)) => Some(ExitCode::from(status.code().unwrap_or(1) as u8)),
        Ok(None) => None,
        Err(e) => {
            ui::error(format!("could not wait for the program: {e}"));
            Some(ExitCode::FAILURE)
        }
    }
}

/// Each file `checked` was loaded from, and when it was last changed.
fn files(checked: &Checked) -> HashMap<PathBuf, Option<SystemTime>> {
    (checked.ast.modules.iter())
        .flat_map(|m| m.files.iter())
        .filter_map(|f| f.path())
        .map(|p| (p.to_path_buf(), modified(p)))
        .collect()
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl Watch {
    /// Whether any file changed since it was last looked at; each is noted as it is now.
    fn changed(&mut self) -> bool {
        let mut changed = false;
        for (path, when) in self.files.iter_mut() {
            let now = modified(path);
            if now != *when {
                *when = now;
                changed = true;
            }
        }
        changed
    }

    /// Swaps in each of `checked`'s shaders whose source changed, if what the CPU gives it
    /// didn't, and says what it did and what needs the program built again.
    fn swap(&mut self, checked: &Checked) {
        let mut swapped = Vec::new();
        let mut kept = Vec::new();
        let mut written = BTreeSet::new();
        for shader in &checked.shaders {
            written.insert(shader.hot.clone());
            let Some((cpu, source)) = self.shaders.get(&shader.hot) else {
                kept.push(format!("{} is new", shader.name));
                continue;
            };
            if *source == shader.wgsl {
                continue;
            }
            if *cpu != interface(&shader.wgsl) {
                kept.push(format!("{}'s uniforms, inputs or outputs changed", shader.name));
                continue;
            }
            match self.write(&format!("{}.wgsl", shader.hot), &shader.wgsl) {
                Ok(()) => {
                    if let Some((_, source)) = self.shaders.get_mut(&shader.hot) {
                        *source = shader.wgsl.clone();
                    }
                    swapped.push(shader.name.clone());
                }
                Err(e) => ui::error(format!("could not write {}: {e}", shader.hot)),
            }
        }
        let gone = self.shaders.keys().filter(|k| !written.contains(*k)).count();
        if gone > 0 {
            kept.push(format!("{gone} no longer asked for"));
        }
        if !swapped.is_empty() {
            self.generation += 1;
            if let Err(e) = self.write("generation", &self.generation.to_string()) {
                ui::error(format!("could not write the generation: {e}"));
            }
            ui::success("compiled", swapped.join(", "));
        }
        if !kept.is_empty() {
            ui::diagnostic(&Diagnostic::note(msg![
                "build the program again to see the rest: ",
                kept.join("; ")
            ]));
        } else if swapped.is_empty() {
            ui::success("checked", "no shader changed; the code the CPU runs is swapped only by building again");
        }
    }

    /// Writes `text` to the file `name` in the folder at once: it's written beside it first,
    /// so the program never reads half of it.
    fn write(&self, name: &str, text: &str) -> std::io::Result<()> {
        let path = self.dir.join(name);
        let part = self.dir.join(format!("{name}.part"));
        std::fs::write(&part, text)?;
        std::fs::rename(&part, &path)
    }
}

/// What of shader `wgsl` the CPU's side depends on: the structs, the bindings, and how its
/// entry points are called (`vs_main`, `fs_main`, `cs_main` and their attributes). Not its
/// functions' bodies, constants or comments, which can change while the program runs.
fn interface(wgsl: &str) -> String {
    let mut out = String::new();
    let mut depth = 0i64;
    let mut in_function = false;
    for line in wgsl.lines() {
        let trimmed = line.trim();
        if depth == 0 {
            let function = trimmed.starts_with("fn ");
            in_function = function;
            let entry = ["fn vs_main(", "fn fs_main(", "fn cs_main("].iter().any(|e| trimmed.starts_with(e));
            let kept = match () {
                _ if trimmed.is_empty() || trimmed.starts_with("//") => false,
                _ if trimmed.starts_with("const ") => false,
                _ if function => entry,
                _ => true,
            };
            if kept {
                out.push_str(trimmed);
                out.push('\n');
            }
        } else if !in_function && !trimmed.starts_with("//") {
            out.push_str(trimmed);
            out.push('\n');
        }
        depth += trimmed.matches('{').count() as i64 - trimmed.matches('}').count() as i64;
        if depth <= 0 {
            depth = 0;
            in_function = false;
        }
    }
    out
}
