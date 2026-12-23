//! What a build runs besides som: the C code the program's packages are built with, how it's compiled, and the
//! programs each `build` starts. Whoever builds it says they trust that first, and what they trusted is kept on this
//! computer, so it's asked about again only when it changes (`docs/build-plan.md`).
//!
//! `~/.som/trusted/` has a file for each package, named after its repository, or its folder if it's of this
//! computer. Its first line is that name, whole; then each thing that was trusted of it, the lines of the plan,
//! after an empty line. Several, as two programs can use a package at two commits.

use std::path::{Path, PathBuf};

use crate::package::{BuildStep, ExternCode, Step};
use crate::toolchain::Toolchain;
use crate::{Error, Options};

/// Everything a build of a program runs, a package at a time, in the order it does.
pub struct Plan {
    /// Those that run anything.
    pub packages: Vec<Planned>,
    steps: Vec<Step>,
    toolchain: Toolchain,
}

/// What building one package runs.
pub struct Planned {
    pub name: String,
    /// `github.com/owner/repo at 41d3f131`, or its folder.
    pub place: String,
    /// The packages that use it: none for the program itself.
    pub used_by: Vec<String>,
    pub lines: Vec<Line>,
    pub state: State,
    /// What it's kept by: its repository, and the folder in it, or its folder on this computer.
    key: String,
}

/// Whether what a package runs is trusted.
pub enum State {
    Trusted,
    New,
    /// It was, but it was these lines then.
    Changed(Vec<String>),
}

/// One thing that's run, or how it is.
pub struct Line {
    /// `runs`, `compiles`, `flags`: what's said is about.
    pub verb: &'static str,
    /// What's trusted, with the verb: a change to it is asked about again.
    pub text: String,
    /// More, to see what it comes down to, which isn't compared.
    pub details: Vec<String>,
    /// What in it deserves a second look, and why.
    pub warnings: Vec<(String, &'static str)>,
}

const RUNS: &str = "runs";

impl Line {
    fn new(verb: &'static str, text: String) -> Line {
        Line {
            verb,
            text: plain(&text),
            details: Vec::new(),
            warnings: Vec::new(),
        }
    }

    /// As it's kept.
    pub fn kept(&self) -> String {
        format!("{} {}", self.verb, self.text)
    }
}

impl Plan {
    /// What building the program at `path` runs. Its packages and their C code are fetched for it, which runs
    /// none of it.
    pub fn of(path: &Path, options: &Options) -> Result<Plan, Vec<Error>> {
        let root = crate::load::program_folder(path);
        let steps = crate::package::in_build_order(&root, options)?;
        let toolchain = options.toolchain.clone();
        let packages = (steps.iter())
            .filter_map(|step| planned(step, &root, &toolchain))
            .collect();
        Ok(Plan {
            packages,
            steps,
            toolchain,
        })
    }

    /// Those that aren't trusted as they are.
    pub fn untrusted(&self) -> impl Iterator<Item = &Planned> {
        (self.packages.iter()).filter(|p| !matches!(p.state, State::Trusted))
    }

    /// Keeps that all of it is trusted, for the next time: or why it can't be kept.
    pub fn trust(&self) -> Result<(), String> {
        self.untrusted().try_for_each(Planned::trust)
    }

    /// Runs it, trusted or not: that's for who calls this.
    pub fn run(&self) -> Result<(), Vec<Error>> {
        match self.packages.is_empty() {
            true => Ok(()),
            false => crate::package::run_steps(&self.steps, &self.toolchain),
        }
    }
}

/// What `step` runs, if anything.
fn planned(step: &Step, root: &Path, toolchain: &Toolchain) -> Option<Planned> {
    let folder = &step.found.folder;
    let commit = (step.found.git.as_ref()).map(|(repo, at)| crate::package::commit_at(root, repo, at));
    // In the order it's run. For another system no `build` is.
    let mut lines: Vec<Line> = match toolchain.target.is_cross() {
        true => Vec::new(),
        false => (step.package.build.iter())
            .map(|build| run_line(build, folder, commit.as_deref()))
            .collect(),
    };
    lines.extend(extern_lines(step, root, toolchain));
    if lines.is_empty() {
        return None;
    }
    let whole = folder.canonicalize().unwrap_or_else(|_| folder.clone());
    let (key, place) = match (&step.found.git, commit) {
        (Some((repo, _)), Some(commit)) => {
            let checkout = crate::package::checkout_of(repo, &commit);
            let inside = folder.strip_prefix(&checkout).unwrap_or(Path::new(""));
            let key = match inside.as_os_str().is_empty() {
                true => repo.clone(),
                false => format!("{repo}/{}", inside.display()),
            };
            let place = format!("{key} at {commit}");
            (key, place)
        }
        _ => (whole.display().to_string(), whole.display().to_string()),
    };
    let key = plain(&key);
    let state = state(&key, &lines, toolchain.target.is_cross());
    Some(Planned {
        name: plain(&step.package.name),
        place: plain(&place),
        used_by: step.used_by.iter().map(|name| plain(name)).collect(),
        lines,
        state,
        key,
    })
}

/// The C code of `step`, a library at a time, and how it's compiled.
fn extern_lines(step: &Step, root: &Path, toolchain: &Toolchain) -> Vec<Line> {
    let folder = &step.found.folder;
    let mut lines = Vec::new();
    for (name, parts) in crate::extern_code::libraries(&step.package) {
        for (i, part) in parts.iter().enumerate() {
            let commit = crate::package::repo_of(&part.url)
                .map(|repo| crate::package::commit_at(root, &repo, &part.at))
                .unwrap_or_else(|| part.at.clone());
            let of = format!("{} at {commit}", part.url);
            lines.extend((part.patches.iter()).map(|patch| {
                // A package that's being worked on is asked about when what it says changes, not its files.
                let contents = match step.found.git.is_some() {
                    true => format!(", which is {}", contents_of(&folder.join(patch))),
                    false => String::new(),
                };
                let mut line = Line::new("patches", format!("{of} with {}{contents}", patch.display()));
                line.details.push(plain(&folder.join(patch).display().to_string()));
                line
            }));
            lines.push(compile_line(name, &of, part));
            if i + 1 == parts.len()
                && let Some(line) = lines.last_mut()
                && let Some((files, command)) =
                    crate::extern_code::preview(folder, name, &parts, toolchain)
            {
                let files = match files {
                    1 => "1 file".to_string(),
                    n => format!("{n} files, each"),
                };
                line.details.push(plain(&format!("{files} with {command}")));
            }
            lines.extend(setting_lines(name, part));
        }
    }
    lines
}

fn compile_line(name: &str, of: &str, part: &ExternCode) -> Line {
    let mut said = Vec::new();
    if !part.sources.is_empty() {
        said.push(typed(&part.sources));
    }
    if !part.skip.is_empty() {
        said.push(format!("but not {}", typed(&part.skip)));
    }
    if !part.glue.is_empty() {
        said.push(format!("the package's {}", typed(&part.glue)));
    }
    let mut line = Line::new("compiles", format!("{name} of {of}: {}", said.join(", ")));
    line.warnings
        .extend(part.glue.iter().filter(|p| leaves(p)).map(|p| (plain(p), OUTSIDE)));
    line
}

/// The flags, constants and folders a library is compiled with.
fn setting_lines(name: &str, part: &ExternCode) -> Vec<Line> {
    let mut lines = Vec::new();
    if !part.flags.is_empty() {
        let mut line = Line::new("flags", format!("of {name}: {}", typed(&part.flags)));
        line.warnings.extend(
            (part.flags.iter())
                .filter(|flag| !harmless(flag))
                .map(|flag| (plain(flag), "isn't a flag known to be harmless: some have the C compiler run or read other files")),
        );
        lines.push(line);
    }
    if !part.defines.is_empty() {
        lines.push(Line::new("defines", format!("of {name}: {}", typed(&part.defines))));
    }
    if part.include.iter().any(|i| i != ".") {
        let mut line = Line::new("includes", format!("of {name}: {}", typed(&part.include)));
        line.warnings
            .extend(part.include.iter().filter(|p| leaves(p)).map(|p| (plain(p), OUTSIDE)));
        lines.push(line);
    }
    lines
}

const OUTSIDE: &str = "is outside the package and its C code";

/// Whether `path`, relative to a folder, is out of it.
fn leaves(path: &str) -> bool {
    use std::path::Component;
    !(Path::new(path).components()).all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// Whether the C compiler's `flag` is known to do no more than say how code is compiled. Not a list of
/// the bad ones, which would always miss one.
fn harmless(flag: &str) -> bool {
    // `-Wl,…` gives the rest to another tool, and `-mllvm` what comes after it.
    let passes_on = flag.contains(',') || flag == "-mllvm";
    let known = [
        "-std=", "-O", "-W", "-m", "-D", "-fno-", "-ffp-contract=", "-fvisibility=",
    ];
    !passes_on && known.iter().any(|start| flag.starts_with(start))
}

/// `build`, of the package in `folder`, at `commit` if it's fetched: what it runs may be another at each.
fn run_line(build: &BuildStep, folder: &Path, commit: Option<&str>) -> Line {
    let mut text = typed(std::iter::once(&build.program).chain(&build.args));
    if !build.folder.as_os_str().is_empty() && build.folder != Path::new(".") {
        text.push_str(&format!(" in {}", build.folder.display()));
    }
    if let Some(commit) = commit {
        text.push_str(&format!(" at {commit}"));
    }
    let mut line = Line::new(RUNS, text);
    let from = folder.join(&build.folder);
    // `make` says little by itself.
    let makefile = (Path::new(&build.program).file_name())
        .is_some_and(|name| name == "make" || name == "gmake")
        .then_some("Makefile");
    let named = std::iter::once(build.program.as_str())
        .chain(build.args.iter().map(String::as_str))
        .chain(makefile);
    for word in named {
        let file = from.join(word);
        if file.is_file() && !Path::new(word).is_absolute() {
            line.details.push(plain(&format!("reads {}", file.display())));
        }
    }
    line
}

/// What the file at `path` holds, as git names it: another for any change.
fn contents_of(path: &Path) -> String {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    crate::package::git(&["hash-object", "--no-filters", "--", &path.to_string_lossy()], None)
        .map_or_else(|_| "unread".to_string(), |hash| hash.trim().to_string())
}

/// `words` as they're typed, one that isn't plain in quotes.
fn typed<'a>(words: impl IntoIterator<Item = &'a String>) -> String {
    let plain = |c: char| c.is_alphanumeric() || "-_./=:+@%*?,".contains(c);
    (words.into_iter())
        .map(|word| match !word.is_empty() && word.chars().all(plain) {
            true => word.clone(),
            false => format!("{word:?}"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `text` on one line, with nothing in it a terminal acts on or that's shown as something else: what a
/// package says of itself can't change how it's shown, nor what's kept of it.
fn plain(text: &str) -> String {
    let hides = |c: char| {
        c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    text.chars()
        .flat_map(|c| match hides(c) {
            true => c.escape_default().collect::<Vec<_>>(),
            false => vec![c],
        })
        .collect()
}

/// Where what's trusted is kept: `$SOM_TRUSTED`, or `~/.som/trusted`. Not in the program's folder: a repository
/// could say its own commands are.
fn folder() -> Result<PathBuf, String> {
    if let Some(folder) = std::env::var_os("SOM_TRUSTED").filter(|f| !f.is_empty()) {
        return Ok(PathBuf::from(folder));
    }
    std::env::home_dir()
        .filter(|home| home.is_absolute())
        .map(|home| home.join(".som").join("trusted"))
        .ok_or_else(|| "there's no home folder to keep it in".to_string())
}

/// The file `key` is kept in: its name, and a hash of it, as two can be the same without what a file name can't have.
fn file_of(key: &str) -> Result<PathBuf, String> {
    let name: String = (key.trim_start_matches('/').chars())
        .map(|c| match c.is_ascii_alphanumeric() || "-._".contains(c) {
            true => c,
            false => '_',
        })
        .collect();
    // A file name has an end: 255 bytes on most systems.
    let start = name.len().saturating_sub(150);
    // FNV-1a, the same in every som.
    let hash = (key.bytes()).fold(0xcbf29ce484222325u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
    Ok(folder()?.join(format!("{}-{hash:016x}", &name[start..])))
}

/// What was trusted of `key`, each the lines of a plan, the last one last.
fn trusted(key: &str) -> Vec<Vec<String>> {
    let text = file_of(key).and_then(|file| std::fs::read_to_string(file).map_err(|e| e.to_string()));
    let text = text.unwrap_or_default();
    let mut blocks = text
        .split("\n\n")
        .map(|block| block.lines().map(str::to_string).collect::<Vec<_>>());
    match blocks.next() {
        Some(first) if first == [key] => blocks.filter(|block| !block.is_empty()).collect(),
        _ => Vec::new(),
    }
}

/// Whether `lines` were trusted of `key`: all of it, but for another system what was trusted can also have the
/// commands that aren't run for it.
fn state(key: &str, lines: &[Line], cross: bool) -> State {
    let lines: Vec<String> = lines.iter().map(Line::kept).collect();
    let runs = format!("{RUNS} ");
    let same = |block: &Vec<String>| {
        (block.iter().filter(|line| !(cross && line.starts_with(&runs)))).eq(lines.iter())
    };
    let mut before = trusted(key);
    match before.iter().any(same) {
        true => State::Trusted,
        false => before.pop().map_or(State::New, State::Changed),
    }
}

impl Planned {
    /// Keeps that it's trusted as it is.
    fn trust(&self) -> Result<(), String> {
        let file = file_of(&self.key)?;
        let mut blocks = vec![vec![self.key.clone()]];
        blocks.extend(trusted(&self.key));
        blocks.push(self.lines.iter().map(Line::kept).collect());
        let text = (blocks.iter())
            .map(|block| block.join("\n") + "\n")
            .collect::<Vec<_>>()
            .join("\n");
        // Whole or not at all: another som may be reading it.
        let partial = file.with_extension(format!("{}.partial", std::process::id()));
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new("")))
            .and_then(|()| std::fs::write(&partial, text))
            .and_then(|()| std::fs::rename(&partial, &file))
            .map_err(|e| format!("can't write `{}`: {e}", file.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flag_is_harmless_only_if_it_is_known_to_be() {
        for flag in ["-std=c++17", "-O2", "-Wall", "-msse4.2", "-DA=1", "-fno-rtti", "-ffp-contract=off"] {
            assert!(harmless(flag), "{flag}");
        }
        for flag in ["-fplugin=./x.so", "-B.", "-wrapper", "@file", "-I/etc", "-include", "-Wl,-x", "-Wp,-x", "-mllvm", "x.c"] {
            assert!(!harmless(flag), "{flag}");
        }
    }

    #[test]
    fn what_a_package_says_cant_change_how_it_is_shown() {
        assert_eq!(plain("a\nruns b\u{1b}[2J\u{202e}"), "a\\nruns b\\u{1b}[2J\\u{202e}");
        assert_eq!(typed(&["sh".into(), "-c".into(), "a b".into(), String::new()]), "sh -c \"a b\" \"\"");
    }

    #[test]
    fn a_path_out_of_its_folder() {
        assert!(leaves("../x.c") && leaves("a/../../b") && leaves("/etc"));
        assert!(!leaves("src/x.c") && !leaves("."));
    }
}
