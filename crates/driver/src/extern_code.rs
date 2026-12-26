//! The C code a package is built with, `Dependency::C` in its `@package.som`: each library, one
//! `name` of one or more repositories, is a folder in the package's `.build/extern/<name>/`,
//! which is where a `use extern` finds it:
//!
//! ```text
//! .build/extern/stb/
//!     libstb.a      what compiling it made
//!     package       the package's folder: the glue that goes with it, and its headers
//!     repo0         the repository, fetched and patched, in the cache: the first of the library's
//!     obj/          what each file was compiled to, with how, and the files it read
//!     wasm32-wasi/  the library, its `obj/` and `link`, made for another system
//! ```
//!
//! The links are made when the package is read, so its headers can be imported; the compiling is
//! `som build`'s, before anything is checked.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use crate::package::{Dependency, ExternCode, Package, fetch_in, link_to, patched, unlink};
use crate::toolchain::Toolchain;

/// Where what's made of libraries is, in a package's `.build/`.
pub(crate) const EXTERN_DIR: &str = "extern";

/// The folder of library `name` of the package in `package`.
pub(crate) fn folder_of(package: &Path, name: &str) -> PathBuf {
    package
        .join(som_lang::BUILD_DIR)
        .join(EXTERN_DIR)
        .join(name)
}

/// The C code `package` says it's built with, a library for each name: what it's of, in the order
/// it's written.
pub(crate) fn libraries(package: &Package) -> BTreeMap<&str, Vec<&ExternCode>> {
    let mut found: BTreeMap<&str, Vec<&ExternCode>> = BTreeMap::new();
    for used in &package.uses {
        if let Dependency::Extern(code) = used {
            found.entry(code.name.as_str()).or_default().push(code);
        }
    }
    found
}

/// What's wrong with C code a package is built with: of `url`'s entry, at the value written after
/// each of `find` in turn (the url, then the file or folder it's about), and what.
pub(crate) struct Problem {
    pub find: Vec<String>,
    pub message: String,
}

/// Gets the C code `package`, in `folder`, is built with, and links it where its library is made:
/// each repository at the commit the `@package.lock` in `root` says, with its patches applied.
/// What's wrong with it, as it's found: that a file the package says it has isn't there, that a
/// pattern matches nothing in what's fetched, and why something can't be. What the package's `build` may make is
/// looked for once that ran, by `compile`.
pub(crate) fn prepare(folder: &Path, package: &Package, root: &Path) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (name, parts) in libraries(package) {
        let dir = folder_of(folder, name);
        let here = |message: String| Problem {
            find: Vec::new(),
            message,
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            problems.push(here(format!("can't make `{}`: {e}", dir.display())));
            continue;
        }
        if let Err(message) = link(&dir.join("package"), folder) {
            problems.push(here(message));
        }
        // Whose headers are the library's own, as `use extern` reads them: the package's, which is
        // the glue, and what each repository says.
        let said = (parts.iter().enumerate()).flat_map(|(i, part)| {
            let place = dir.join(format!("repo{i}"));
            part.headers.iter().map(move |header| place.join(header))
        });
        let own: Vec<String> = std::iter::once(dir.join("package"))
            .chain(said)
            .map(|path| {
                std::path::absolute(&path)
                    .unwrap_or(path)
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        let _ = std::fs::write(dir.join("headers"), own.join("\n") + "\n");
        for (i, part) in parts.iter().enumerate() {
            let group = group_of(name);
            let about = |value: &str, message: String| Problem {
                find: vec![part.url.clone(), value.to_string()],
                message,
            };
            let mut missing = missing_patches(folder, part);
            if package.build.is_empty() {
                missing.extend(missing_glue(folder, part));
            }
            problems.extend(
                missing
                    .into_iter()
                    .map(|(value, message)| about(&value, message)),
            );
            let placed =
                fetch_in(&part.url, &part.at, root, Some(&group)).and_then(|(place, _)| match part
                    .patches
                    .is_empty()
                {
                    true => Ok(place),
                    false => patched(&place, folder, &part.patches, &group),
                });
            let place = match placed {
                Ok(place) => place,
                Err(message) => {
                    // What it says is wrong with `at`, or with a patch, or else with the repository.
                    let patch = part
                        .patches
                        .iter()
                        .find(|p| message.contains(&*p.to_string_lossy()));
                    let value = match (patch, crate::package::blames_at(&message)) {
                        (Some(patch), _) => patch.to_string_lossy().into_owned(),
                        (None, true) => part.at.clone(),
                        (None, false) => String::new(),
                    };
                    problems.push(match value.is_empty() {
                        true => Problem {
                            find: vec![part.url.clone()],
                            message,
                        },
                        false => about(&value, message),
                    });
                    continue;
                }
            };
            if package.build.is_empty() {
                problems.extend(
                    missing_in(&place, part)
                        .into_iter()
                        .map(|(value, message)| about(&value, message)),
                );
            }
            if let Err(message) = link(&dir.join(format!("repo{i}")), &place) {
                problems.push(here(message));
            }
        }
    }
    problems
}

/// The glue the package says is in it, and isn't.
pub(crate) fn missing_glue(folder: &Path, part: &ExternCode) -> Vec<(String, String)> {
    part.glue
        .iter()
        .filter(|g| !folder.join(g).is_file())
        .map(|g| {
            (
                g.clone(),
                format!("cannot find file `{g}`: glue is C or C++ beside the `@package.som`"),
            )
        })
        .collect()
}

/// The patches the package says are in it, and aren't.
pub(crate) fn missing_patches(folder: &Path, part: &ExternCode) -> Vec<(String, String)> {
    part.patches
        .iter()
        .filter(|p| !folder.join(p).is_file())
        .map(|p| {
            let shown = p.to_string_lossy().into_owned();
            (
                shown.clone(),
                format!("cannot find patch `{shown}`: relative to the `@package.som`"),
            )
        })
        .collect()
}

/// What the entry says is in the repository `place`, and isn't: files its `sources` patterns
/// match, and the folders of `include` and `headers`. Said once for a repository as it is.
pub(crate) fn missing_in(place: &Path, part: &ExternCode) -> Vec<(String, String)> {
    use std::collections::HashMap;
    static CHECKED: Mutex<Option<HashMap<String, Vec<(String, String)>>>> = Mutex::new(None);
    let key = format!(
        "{}\0{:?}\0{:?}\0{:?}",
        place.display(),
        part.sources,
        part.include,
        part.headers
    );
    if let Some(known) = CHECKED
        .lock()
        .ok()
        .and_then(|c| c.as_ref()?.get(&key).cloned())
    {
        return known;
    }
    let mut missing = Vec::new();
    for pattern in &part.sources {
        if expand(place, std::slice::from_ref(pattern), &[]).is_err() {
            missing.push((
                pattern.clone(),
                format!("no file matches `{pattern}`: in the repository"),
            ));
        }
    }
    for folder in part.include.iter().chain(&part.headers) {
        if !place.join(folder).is_dir() {
            missing.push((
                folder.clone(),
                format!("cannot find folder `{folder}`: in the repository"),
            ));
        }
    }
    if let Ok(mut checked) = CHECKED.lock() {
        checked
            .get_or_insert_with(HashMap::new)
            .insert(key, missing.clone());
    }
    missing
}

/// A link at `at` to `to`: made anew if it was to another, and never over what isn't one.
fn link(at: &Path, to: &Path) -> Result<(), String> {
    // From where the link is, not where som was started.
    let to = std::path::absolute(to).map_err(|e| format!("can't find `{}`: {e}", to.display()))?;
    let to = to.as_path();
    if std::fs::read_link(at).is_ok_and(|was| was == to) {
        return Ok(());
    }
    let _alone = crate::package::alone(&at.with_file_name("links"));
    match std::fs::read_link(at) {
        // Another som made it while this one waited.
        Ok(was) if was == to => return Ok(()),
        Ok(_) => unlink(at)
            .map_err(|e| format!("can't replace `{}`: {e}", at.display()))?,
        Err(_) if at.symlink_metadata().is_ok() => {
            return Err(format!(
                "`{}` is there already, and not a link som made",
                at.display()
            ));
        }
        Err(_) => {}
    }
    link_to(to, at).map_err(|e| format!("can't link `{}`: {e}", at.display()))
}

/// What went wrong compiling: the command, how it ended, and what it printed.
pub(crate) struct Failure {
    pub command: String,
    pub status: String,
    pub output: String,
}

/// Compiles the libraries of `package`, in `folder`: each file that changed since it was last
/// compiled (or how: the command is kept with what it made, and the files it read), and archives
/// them as `lib<name>.a`, unless nothing did.
pub(crate) fn compile(
    folder: &Path,
    package: &Package,
    toolchain: &Toolchain,
) -> Result<(), Failure> {
    for (name, parts) in libraries(package) {
        if !package.build.is_empty() {
            made_by_build(folder, name, &parts)?;
        }
        crate::timings::time_in(Some(&group_of(name)), "build", || {
            // A fetched package is shared by every program that uses it.
            let _alone = crate::package::alone(&folder_of(folder, name).join("library"));
            compile_library(folder, name, &parts, toolchain)
        })?;
    }
    Ok(())
}

/// Whether the files library `name` is of are there, once the `build` of its package has made what it makes.
fn made_by_build(folder: &Path, name: &str, parts: &[&ExternCode]) -> Result<(), Failure> {
    let dir = folder_of(folder, name);
    let missing: Vec<String> = (parts.iter().enumerate())
        .flat_map(|(i, part)| {
            let mut missing = missing_glue(folder, part);
            missing.extend(missing_in(&dir.join(format!("repo{i}")), part));
            missing
        })
        .map(|(_, message)| message)
        .collect();
    match missing.is_empty() {
        true => Ok(()),
        false => Err(Failure {
            command: format!("compiling {name}"),
            status: "a file isn't there, nor made by `build`".into(),
            output: missing.join("\n"),
        }),
    }
}

/// The line of library `name` in the build's progress: its `clone`, `patch` and `build` are steps
/// of it.
pub(crate) fn group_of(name: &str) -> String {
    format!("{}{name}", crate::timings::EXTERN)
}

/// How many files library `name`, of `parts`, of the package in `folder` is compiled from, and the command for
/// one of them, with what's in the library's folder named from there.
pub(crate) fn preview(
    folder: &Path,
    name: &str,
    parts: &[&ExternCode],
    toolchain: &Toolchain,
) -> Option<(usize, String)> {
    let dir = folder_of(folder, name);
    let jobs = jobs_of(&dir, parts).ok()?;
    let command = typed(&command_of(toolchain, jobs.first()?, &includes_of(&dir, parts)));
    let file = jobs.first()?.file.display().to_string();
    let command = format!("{command} {file}").replace(&format!("{}/", dir.display()), "");
    Some((jobs.len(), command))
}

/// Where `#include` looks for the library in `dir`: what each repository says, `.` if it says nothing, and the
/// package's, for the glue.
fn includes_of(dir: &Path, parts: &[&ExternCode]) -> Vec<PathBuf> {
    (parts.iter().enumerate())
        .flat_map(|(i, part)| {
            let place = dir.join(format!("repo{i}"));
            part.include.iter().map(move |include| place.join(include))
        })
        .chain([dir.join("package"), dir.join("package").join("include")])
        .filter(|dir| dir.is_dir())
        .collect()
}

/// The files the library in `dir` is compiled from.
fn jobs_of<'a>(dir: &Path, parts: &[&'a ExternCode]) -> Result<Vec<Job<'a>>, Failure> {
    let mut jobs = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        let place = dir.join(format!("repo{i}"));
        let mut files = expand(&place, &part.sources, &part.skip).map_err(|message| Failure {
            command: format!("sources of {}", part.url),
            status: "failed".into(),
            output: message,
        })?;
        files.extend(part.glue.iter().map(|glue| dir.join("package").join(glue)));
        jobs.extend(files.into_iter().map(|file| Job { file, part: *part }));
    }
    Ok(jobs)
}

/// Compiles library `name`, of `parts`, of the package in `folder`.
fn compile_library(
    folder: &Path,
    name: &str,
    parts: &[&ExternCode],
    toolchain: &Toolchain,
) -> Result<(), Failure> {
    {
        let dir = folder_of(folder, name);
        let made = crate::extern_dir::made_in(&dir, &toolchain.target);
        let includes = includes_of(&dir, parts);
        let jobs = jobs_of(&dir, parts)?;
        let objects = (jobs.iter())
            .map(|job| object_of(&dir, &made, &job.file))
            .collect::<Vec<PathBuf>>();
        let rebuilt = run_jobs(toolchain, &jobs, &objects, &includes)?;
        archive(toolchain, &made, name, &objects, rebuilt)?;
        // What the program is linked with besides the library, as its folder's `link` says: the
        // runtime C++ needs, which is the compiler's.
        let link = made.join("link");
        match jobs.iter().any(|job| is_cxx(&job.file)) {
            true => {
                let _ = std::fs::write(&link, format!("{}\n", toolchain.cxx_runtime_flag()));
            }
            false => {
                let _ = std::fs::remove_file(&link);
            }
        }
    }
    Ok(())
}

/// Whether `file` is C++: `.cpp`, `.cc`, `.cxx`.
fn is_cxx(file: &Path) -> bool {
    file.extension()
        .is_some_and(|e| matches!(e.to_str(), Some("cpp" | "cc" | "cxx" | "c++")))
}

struct Job<'a> {
    file: PathBuf,
    part: &'a ExternCode,
}

/// Where `file`, under `dir`, is compiled to, in `made`: `obj/repo0_src_a.c.o`.
fn object_of(dir: &Path, made: &Path, file: &Path) -> PathBuf {
    let relative = file.strip_prefix(dir).unwrap_or(file);
    let slug: String = (relative.to_string_lossy())
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    made.join("obj").join(format!("{slug}.o"))
}

/// Compiles each of `jobs` that's out of date, on every core: whether any was.
fn run_jobs(
    toolchain: &Toolchain,
    jobs: &[Job],
    objects: &[PathBuf],
    includes: &[PathBuf],
) -> Result<bool, Failure> {
    let next = AtomicUsize::new(0);
    let rebuilt = AtomicUsize::new(0);
    let failed: Mutex<Option<Failure>> = Mutex::new(None);
    let workers = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .min(jobs.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= jobs.len() || failed.lock().is_ok_and(|f| f.is_some()) {
                        return;
                    }
                    match compile_one(toolchain, &jobs[i], &objects[i], includes) {
                        Ok(true) => {
                            rebuilt.fetch_add(1, Ordering::Relaxed);
                        }
                        Ok(false) => {}
                        Err(failure) => {
                            if let Ok(mut slot) = failed.lock() {
                                slot.get_or_insert(failure);
                            }
                        }
                    }
                }
            });
        }
    });
    match failed.into_inner().ok().flatten() {
        Some(failure) => Err(failure),
        None => Ok(rebuilt.load(Ordering::Relaxed) > 0),
    }
}

/// What compiles `job`, but for the names of the file and what it makes.
fn command_of(toolchain: &Toolchain, job: &Job, includes: &[PathBuf]) -> Command {
    let mut cmd = match is_cxx(&job.file) {
        true => toolchain.cxx_command(),
        false => toolchain.c_command(),
    };
    cmd.args([
        "-c",
        "-O2",
        "-fPIC",
        "-ffunction-sections",
        "-fdata-sections",
        "-w",
    ]);
    cmd.args(includes.iter().map(|dir| format!("-I{}", dir.display())));
    cmd.args(job.part.defines.iter().map(|define| format!("-D{define}")));
    cmd.args(&job.part.flags);
    cmd
}

/// Compiles one file, unless its object is newer than it and every file it read, and was made
/// the same way: whether it did.
fn compile_one(
    toolchain: &Toolchain,
    job: &Job,
    object: &Path,
    includes: &[PathBuf],
) -> Result<bool, Failure> {
    let mut cmd = command_of(toolchain, job, includes);
    let depfile = object.with_extension("d");
    cmd.arg("-MMD")
        .arg("-MF")
        .arg(&depfile)
        .arg("-o")
        .arg(object)
        .arg(&job.file);
    let shown = typed(&cmd);
    let kept = object.with_extension("cmd");
    if up_to_date(&job.file, object, &depfile, &kept, &shown) {
        return Ok(false);
    }
    if let Some(parent) = object.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let out = cmd.output().map_err(|e| Failure {
        command: shown.clone(),
        status: "can't run it".into(),
        output: e.to_string(),
    })?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&kept);
        let mut output = String::from_utf8_lossy(&out.stdout).into_owned();
        output.push_str(&String::from_utf8_lossy(&out.stderr));
        return Err(Failure {
            command: shown,
            status: out.status.to_string(),
            output,
        });
    }
    let _ = std::fs::write(&kept, &shown);
    Ok(true)
}

/// Whether `object` was made from `source`, and the files `depfile` says it read, as they are,
/// by the command `shown`, which `kept` has.
fn up_to_date(source: &Path, object: &Path, depfile: &Path, kept: &Path, shown: &str) -> bool {
    if std::fs::read_to_string(kept).ok().as_deref() != Some(shown) {
        return false;
    }
    let Some(made) = modified(object) else {
        return false;
    };
    let read = std::fs::read_to_string(depfile).unwrap_or_default();
    // `a.o: a.c a.h \` and so on: every word but the target and the line continuations.
    let reads = read
        .split_whitespace()
        .filter(|word| *word != "\\" && !word.ends_with(':'));
    std::iter::once(source.to_string_lossy().into_owned())
        .chain(reads.map(str::to_string))
        .all(|file| modified(Path::new(&file)).is_some_and(|time| time <= made))
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// Archives `objects` as `lib<name>.a` in `dir`, if one of them was made again, or there's none
/// of that, or it's of other objects than these.
fn archive(
    toolchain: &Toolchain,
    dir: &Path,
    name: &str,
    objects: &[PathBuf],
    rebuilt: bool,
) -> Result<(), Failure> {
    let library = dir.join(format!("lib{name}.a"));
    let list = dir.join("objects");
    let listed = objects
        .iter()
        .map(|o| o.display().to_string())
        .collect::<Vec<_>>()
        .join("\n");
    if !rebuilt
        && library.is_file()
        && std::fs::read_to_string(&list).ok().as_deref() == Some(listed.as_str())
    {
        return Ok(());
    }
    let _ = std::fs::remove_file(&library);
    let mut cmd = toolchain.ar_command();
    cmd.arg("rcs").arg(&library).args(objects);
    let shown = typed(&cmd);
    let out = cmd.output().map_err(|e| Failure {
        command: shown.clone(),
        status: "can't run it".into(),
        output: e.to_string(),
    })?;
    if !out.status.success() {
        return Err(Failure {
            command: shown,
            status: out.status.to_string(),
            output: String::from_utf8_lossy(&out.stderr).into_owned(),
        });
    }
    let _ = std::fs::write(&list, listed);
    Ok(())
}

/// The files in `place` that `sources` say and `skip` doesn't: globs from `place`, `*` any of one
/// name, `?` one character, `**` any directories. In path order.
fn expand(place: &Path, sources: &[String], skip: &[String]) -> Result<Vec<PathBuf>, String> {
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let mut all = Vec::new();
    walk(place, Path::new(""), &mut all)
        .map_err(|e| format!("can't read `{}`: {e}", place.display()))?;
    all.sort();
    let wanted = |patterns: &[String], path: &str| {
        patterns
            .iter()
            .any(|pattern| glob(pattern.trim_start_matches("./"), path))
    };
    let found: Vec<PathBuf> = (all.into_iter())
        .filter(|relative| {
            let text = relative.to_string_lossy().replace('\\', "/");
            wanted(sources, &text) && !wanted(skip, &text)
        })
        .map(|relative| place.join(relative))
        .collect();
    match found.is_empty() {
        true => Err(format!(
            "{} match nothing in `{}`",
            sources.join(", "),
            place.display()
        )),
        false => Ok(found),
    }
}

/// Every file under `dir`, as a path from `base`, but not in a `.git`.
fn walk(dir: &Path, base: &Path, into: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if name == ".git" {
            continue;
        }
        let path = entry.path();
        let relative = base.join(&name);
        // `is_dir` follows links: a library may be a link to a folder.
        if path.is_dir() {
            walk(&path, &relative, into)?;
        } else {
            into.push(relative);
        }
    }
    Ok(())
}

/// Whether `path`, written with `/`, is what the glob `pattern` says.
fn glob(pattern: &str, path: &str) -> bool {
    fn segments(pattern: &[&str], path: &[&str]) -> bool {
        match pattern.split_first() {
            None => path.is_empty(),
            Some((&"**", rest)) => (0..=path.len()).any(|skipped| segments(rest, &path[skipped..])),
            Some((first, rest)) => {
                !path.is_empty()
                    && name(first.as_bytes(), path[0].as_bytes())
                    && segments(rest, &path[1..])
            }
        }
    }
    fn name(pattern: &[u8], text: &[u8]) -> bool {
        match pattern.split_first() {
            None => text.is_empty(),
            Some((b'*', rest)) => (0..=text.len()).any(|skipped| name(rest, &text[skipped..])),
            Some((b'?', rest)) => !text.is_empty() && name(rest, &text[1..]),
            Some((c, rest)) => text.first() == Some(c) && name(rest, &text[1..]),
        }
    }
    let pattern: Vec<&str> = pattern.split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    segments(&pattern, &path)
}

/// What a `Command` is as it's typed.
fn typed(cmd: &Command) -> String {
    let words = std::iter::once(cmd.get_program()).chain(cmd.get_args());
    words
        .map(|w| w.to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::{glob, link};

    #[test]
    fn a_star_is_within_one_name_and_two_are_any_folders() {
        assert!(glob("src/*.c", "src/a.c"));
        assert!(!glob("src/*.c", "src/render/a.c"));
        assert!(glob("src/**/*.c", "src/render/a.c"));
        assert!(glob("**/*.cpp", "Jolt/Core/a.cpp"));
        assert!(glob("a?.c", "ab.c"));
        assert!(!glob("a?.c", "a.c"));
        assert!(glob("stb.c", "stb.c"));
    }

    #[test]
    fn a_link_is_made_anew_when_it_was_to_another_folder() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("link");
        for name in ["one", "two"] {
            let to = dir.path().join(name);
            std::fs::create_dir(&to).unwrap();
            std::fs::write(to.join("name"), name).unwrap();
            link(&at, &to).unwrap();
            link(&at, &to).unwrap();
            assert_eq!(std::fs::read_to_string(at.join("name")).unwrap(), name);
        }
        // Only the link was replaced, not what was in the folder it was to.
        assert!(dir.path().join("one/name").is_file());
    }

    #[test]
    fn a_folder_that_is_no_link_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("mine");
        std::fs::create_dir(&at).unwrap();
        assert!(link(&at, dir.path()).is_err());
        assert!(at.is_dir());
    }
}
