//! `@package.som`: what a package is, worked out while compiling. The file is checked after
//! the standard library alone, `@package text` is run, and what `Package`'s `written` prop
//! wrote is read back here.

use std::path::{Path, PathBuf};

use som_base::{message as m, msg};

use crate::toolchain::Os;
use crate::{Error, Failed, Options, Session, check_loaded_on, load};

/// What a package's `@package.som` says it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub name: String,
    pub about: String,
    pub license: String,
    pub uses: Vec<Dependency>,
    pub build: Vec<BuildStep>,
}

/// C code of a git repository a package is built with, compiled with it.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternCode {
    /// `host/owner/repo`, then the folder in it if only that is wanted: as `git` says it.
    pub url: String,
    /// A tag, branch or commit.
    pub at: String,
    /// What `use` calls the library it's of: `use jolt`.
    pub name: String,
    /// The header `use` imports: empty, `<name>.h`.
    pub header: String,
    /// Globs from the repository's folder: what's compiled, and what of that isn't.
    pub sources: Vec<String>,
    pub skip: Vec<String>,
    /// Files of the package itself that are compiled with it, relative to the `@package.som`: the glue.
    pub glue: Vec<String>,
    /// Where `#include` looks in the repository.
    pub include: Vec<String>,
    /// Directories of the repository whose headers are the library's own.
    pub headers: Vec<String>,
    /// `-D`, and more flags for the C compiler.
    pub defines: Vec<String>,
    pub flags: Vec<String>,
    /// Unified diffs applied to it, relative to the `@package.som`.
    pub patches: Vec<PathBuf>,
}

/// A C library that has to be installed, with what `@package.som` leaves out filled in.
#[derive(Debug, Clone, PartialEq)]
pub struct SystemLibrary {
    /// What `use` calls it.
    pub name: String,
    /// The header `use` imports: `SDL3/SDL.h`.
    pub header: String,
    /// What's linked: `SDL3`.
    pub library: String,
    /// What Homebrew calls it.
    pub brew: String,
}

/// A C library a package's `use` names.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct UsedLibrary {
    pub name: String,
    pub header: String,
    pub library: String,
}

/// A program that builds a package's C libraries, run from `folder`: `make -C vendor/cui`.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildStep {
    pub program: String,
    pub args: Vec<String>,
    /// Relative to the `@package.som`.
    pub folder: PathBuf,
}

/// Where a package it uses is found.
#[derive(Debug, Clone, PartialEq)]
pub enum Dependency {
    /// A folder of this computer, as written: relative to the `@package.som`.
    Local(PathBuf),
    /// A git repository, at a tag, branch or commit.
    Git { url: String, at: String },
    /// A package of the registry, at the lowest version that does for `version`.
    Registry { name: String, version: String },
    /// A C library that has to be installed.
    System(SystemLibrary),
    /// C code of a git repository, compiled with the package.
    Extern(ExternCode),
}

/// Whether `file` is a package's `@package.som`.
pub fn is_package_file(file: &Path) -> bool {
    file.file_name()
        .is_some_and(|n| n == som_lang::PACKAGE_FILE)
}

/// The `@package.som` in `folder`, if there is one.
pub fn package_file(folder: &Path) -> Option<PathBuf> {
    Some(folder.join(som_lang::PACKAGE_FILE)).filter(|file| file.is_file())
}

/// What the `@package.som` at `file` says its package is: worked out while compiling, after
/// the standard library alone.
pub fn package(file: &Path, options: &Options) -> Result<Package, Failed> {
    let text = package_text(file, options)?;
    Ok(read(&text).unwrap_or_else(|| panic!("`Package::written` wrote what isn't read: {text:?}")))
}

/// What the `@package.som` at `file` gives as `@package text`: its package, written.
fn package_text(file: &Path, options: &Options) -> Result<String, Failed> {
    let failed = |errors: Vec<Error>| Failed {
        errors,
        warnings: Vec::new(),
    };
    let folder = file.parent().unwrap_or(Path::new("."));
    let Some(library) = Session::std_only(folder, options) else {
        // The standard library's own errors: there's no reading a `@package.som` without it.
        return Err(Session::check(options).err().unwrap_or_else(|| failed(Vec::new())));
    };
    let (ast, errors) =
        load::load_package_on(&library.ast, file, &options.toolchain, &options.overlay);
    if !errors.is_empty() {
        return Err(failed(errors.into_iter().map(Error::Load).collect()));
    }
    // Nothing calls `@package text`: the optimizer would take it away.
    let options = Options {
        no_optimize: true,
        test: false,
        ..options.clone()
    };
    let checked = check_loaded_on(ast, &options, &library)?;
    let mir = &checked.mir;
    let func = (mir.funcs.iter_with_ids())
        .find(|(_, f)| f.name == som_lang::PACKAGE_TEXT_FN)
        .map(|(id, _)| id)
        .expect("`@package.som` is given `@package text`");
    let span = mir.funcs[func].span.clone();
    let (value, errors) = som_comptime::call(mir, func, &[], som_lang::PACKAGE_FILE, &span);
    match value {
        Some(som_mir::ConstKind::Str(text)) => Ok(text.to_string()),
        _ => Err(failed(errors.into_iter().map(Error::Comptime).collect())),
    }
}

/// A package as `Package`'s `written` prop writes it: a line for each part, `name json`, its
/// texts with `\`, line breaks and spaces escaped, `\\`, `\n` and `\s`.
fn read(text: &str) -> Option<Package> {
    let mut package = Package {
        name: String::new(),
        about: String::new(),
        license: String::new(),
        uses: Vec::new(),
        build: Vec::new(),
    };
    for line in text.lines() {
        let (key, rest) = line.split_once(' ').unwrap_or((line, ""));
        let mut words = rest.split(' ').map(unescaped);
        let mut word = || words.next();
        match key {
            "name" => package.name = word()?,
            "about" => package.about = word()?,
            "license" => package.license = word()?,
            "local" => package.uses.push(Dependency::Local(PathBuf::from(word()?))),
            "registry" => package.uses.push(Dependency::Registry {
                name: word()?,
                version: word()?,
            }),
            "system" => {
                let (name, header, library, brew) = (word()?, word()?, word()?, word()?);
                let or = |said: String, else_: &str| match said.is_empty() {
                    true => else_.to_string(),
                    false => said,
                };
                package.uses.push(Dependency::System(SystemLibrary {
                    header: or(header, &format!("{name}.h")),
                    library: or(library, &name),
                    brew: or(brew, &name),
                    name,
                }));
            }
            "git" => package.uses.push(Dependency::Git {
                url: word()?,
                at: word()?,
            }),
            "extern" => {
                let (url, at, name, header) = (word()?, word()?, word()?, word()?);
                let name = match name.is_empty() {
                    true => repo_name(&url),
                    false => name,
                };
                package.uses.push(Dependency::Extern(ExternCode {
                    url,
                    at,
                    name,
                    header,
                    sources: Vec::new(),
                    skip: Vec::new(),
                    glue: Vec::new(),
                    include: Vec::new(),
                    headers: Vec::new(),
                    defines: Vec::new(),
                    flags: Vec::new(),
                    patches: Vec::new(),
                }));
            }
            // What the `c` before it is given.
            setting if setting.starts_with("extern.") => {
                let Some(Dependency::Extern(code)) = package.uses.last_mut() else {
                    return None;
                };
                let given: Vec<String> = words.collect();
                match setting {
                    "extern.sources" => code.sources = given,
                    "extern.skip" => code.skip = given,
                    "extern.glue" => code.glue = given,
                    "extern.include" => code.include = given,
                    "extern.headers" => code.headers = given,
                    "extern.defines" => code.defines = given,
                    "extern.flags" => code.flags = given,
                    "extern.patches" => {
                        code.patches = given.into_iter().map(PathBuf::from).collect()
                    }
                    _ => return None,
                }
            }
            "build" => {
                let folder = PathBuf::from(word()?);
                let program = word()?;
                package.build.push(BuildStep {
                    program,
                    args: words.collect(),
                    folder,
                });
            }
            _ => return None,
        }
    }
    Some(package)
}

/// `a\sb` as the `a b` it stands for.
fn unescaped(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('n') => out.push('\n'),
                Some('s') => out.push(' '),
                Some(other) => out.push(other),
                None => out.push('\\'),
            },
            (c, false) => out.push(c),
        }
    }
    out
}

/// A package a `@package.som` uses, found.
pub(crate) struct Found {
    /// The one its own `@package.som` gives, or its folder's.
    pub name: String,
    pub folder: PathBuf,
    /// The repository (`host/owner/repo`) and tag, branch or commit a git one is from.
    pub git: Option<(String, String)>,
}

/// The packages the `@package.som` in `folder` says it uses: a `local` one where it says, a
/// `git` one where it's fetched to, at the commit the `@package.lock` in `root`, the
/// program's folder, says, or where a `@package.local` says. Empty if there's no `@package.som`.
pub(crate) fn dependencies(
    folder: &Path,
    root: &Path,
    options: &Options,
) -> Result<Vec<Found>, Vec<Error>> {
    // `@package.som` checked by its own name has a folder of no name: this one.
    let folder = match folder.as_os_str().is_empty() {
        true => Path::new("."),
        false => folder,
    };
    let Some(file) = package_file(folder) else {
        return Ok(Vec::new());
    };
    let package = cached(&file, options)?;
    let mut found = Vec::new();
    let mut errors = Vec::new();
    // The C code it's built with is there for whatever reads the package: its headers are
    // imported, and what builds it finds the rest.
    for problem in crate::extern_code::prepare(folder, &package, root) {
        errors.push(Error::Load(crate::LoadError::BadDependency {
            file: file.clone(),
            span: locate(&file, options, &problem.find),
            message: problem.message,
        }));
    }
    for used in &package.uses {
        let mut git = None;
        // What's written of it, to say where it's wrong.
        let mut find: Vec<String>;
        let place = match used {
            // Not a package: its code is compiled with this one.
            Dependency::Extern(_) => continue,
            // Nor is this, and it's only missed by what imports it.
            Dependency::System(library) => match misnamed(library) {
                None => continue,
                Some((name, message)) => {
                    find = vec![name];
                    Err(message)
                }
            },
            Dependency::Local(path) => {
                find = vec![path.display().to_string()];
                let place = crate::load::tidy(&folder.join(path));
                match place.is_dir() {
                    true => Ok(place),
                    false => Err(format!(
                        "cannot find folder `{}`: relative to the `@package.som`",
                        path.display()
                    )),
                }
            }
            Dependency::Git { url, at } => {
                find = vec![url.clone()];
                match linked(url, root) {
                    Some(place) => place,
                    None => fetch(url, at, root)
                        .map(|(place, repo)| {
                            git = Some((repo, at.clone()));
                            place
                        })
                        .inspect_err(|message| {
                            if blames_at(message) {
                                find.push(at.clone());
                            }
                        }),
                }
            }
            Dependency::Registry { name, version } => {
                find = vec![name.clone()];
                let chosen = chosen(name, version, root).inspect_err(|message| {
                    if crate::registry::blames_version(message) {
                        find.push(version.clone());
                    }
                });
                chosen.and_then(|l| match linked(&l.repo, root) {
                    Some(place) => place,
                    None => {
                        let place = checkout_of(&l.repo, &l.commit);
                        if !place.is_dir() {
                            clone(&format!("https://{}", l.repo), &l.commit, &place)?;
                        }
                        git = Some((l.repo, l.at));
                        Ok(place)
                    }
                })
            }
        };
        let place = match place {
            Ok(place) => place,
            Err(message) => {
                let span = locate(&file, options, &find);
                errors.push(Error::Load(crate::LoadError::BadDependency {
                    file: file.clone(),
                    message,
                    span,
                }));
                continue;
            }
        };
        let name = match package_file(&place) {
            Some(own) => match cached(&own, options) {
                Ok(own) => own.name,
                Err(mut own) => {
                    errors.append(&mut own);
                    continue;
                }
            },
            None => place
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
        };
        // `use demo` would be the library, and the package couldn't be used.
        let library = package.uses.iter().find_map(|used| match used {
            Dependency::Extern(code) if code.name == name => Some(vec![code.url.clone(), name.clone()]),
            Dependency::System(library) if library.name == name => Some(vec![library.name.clone()]),
            _ => None,
        });
        if let Some(find) = library {
            errors.push(Error::Load(crate::LoadError::BadDependency {
                file: file.clone(),
                message: format!("`{name}` is a package it uses too: give the library another `name`"),
                span: locate(&file, options, &find),
            }));
            continue;
        }
        found.push(Found {
            name,
            folder: place,
            git,
        });
    }
    match errors.is_empty() {
        true => Ok(found),
        false => Err(errors),
    }
}

/// The version of the registry's package `name` the program in `root` has, for one that asks for
/// `wanted`: the one its `@package.lock` says if that does, or else the lowest that does, said there from
/// then on.
fn chosen(name: &str, wanted: &str, root: &Path) -> Result<Locked, String> {
    use crate::registry::{Version, lowest};
    let locked = read_lock(root).into_iter().find(|l| l.is(name));
    let has = locked.as_ref().and_then(Locked::version);
    if let (Some(locked), Some(has), Some(asked)) = (locked, has, Version::read(wanted)) {
        if has.does_for(asked) {
            return Ok(locked);
        }
        // An older one is taken for a newer, if that breaks nothing.
        if locked.conflicts(asked) {
            return Err(format!(
                "`{name}` is wanted at both {has} and {wanted}: a program has one version of a package, and neither does for the other"
            ));
        }
    }
    let locked = Locked::release(name, lowest(name, wanted)?);
    lock_release(root, &locked)?;
    Ok(locked)
}

/// Has the `@package.lock` in `root` say one version of each of the registry's packages that does for
/// everything that uses it: a package found late can ask for a newer version of one found
/// before, and that one's own packages are then others. A version nothing asks for any more is forgotten if
/// it's in the way of one that is. `folder` is the program's, or a package's of it, whose own say is not all
/// there is. What's wrong is said when its packages are loaded.
pub(crate) fn settle(folder: &Path, root: &Path, options: &Options) {
    let whole = match (folder.canonicalize(), root.canonicalize()) {
        (Ok(folder), Ok(root)) => folder == root,
        _ => folder == root,
    };
    let first = read_lock(root);
    // Each is forgotten once, so this ends.
    let mut forgotten: Vec<Locked> = Vec::new();
    loop {
        let before = releases(root);
        let mut folders = vec![folder.to_path_buf()];
        let mut seen: Vec<PathBuf> = Vec::new();
        let mut asked = Vec::new();
        while let Some(folder) = folders.pop() {
            asked.extend(asked_by(&folder, options));
            for found in dependencies(&folder, root, options).unwrap_or_default() {
                if !seen.contains(&found.folder) {
                    seen.push(found.folder.clone());
                    folders.push(found.folder);
                }
            }
        }
        let after = releases(root);
        let stale: Vec<Locked> = (after.iter())
            .filter(|l| whole && in_the_way(l, &asked) && !forgotten.contains(l))
            .cloned()
            .collect();
        if !stale.is_empty() {
            // Not being able to write it is said when the version is chosen.
            let _ = forget(root, &stale);
            forgotten.extend(stale);
            continue;
        }
        // One it had is another version: what that uses is to be found again. Versions only go up.
        if before.iter().all(|l| after.contains(l)) {
            // One that was forgotten is asked for after all, by a package that wasn't found until
            // then: the program wants both, and what was locked stays as it was.
            let both = after.iter().any(|l| asked.iter().any(|(name, v)| l.is(name) && l.conflicts(*v)));
            if both && !forgotten.is_empty() {
                let _writing = WRITING.lock();
                let _ = write_lock(root, &first);
            }
            return;
        }
    }
}

/// The registry's packages the `@package.som` in `folder` asks for, and the version of each.
fn asked_by(folder: &Path, options: &Options) -> Vec<(String, crate::registry::Version)> {
    let package = package_file(folder).and_then(|file| cached(&file, options).ok());
    let uses = package.map(|package| package.uses).unwrap_or_default();
    (uses.into_iter())
        .filter_map(|used| match used {
            Dependency::Registry { name, version } => {
                Some((name, crate::registry::Version::read(&version)?))
            }
            _ => None,
        })
        .collect()
}

/// Whether `locked` is of a package that's `asked` for, but only at versions neither it nor a newer one that
/// can take its place does for. If one of them is, the program does want both.
fn in_the_way(locked: &Locked, asked: &[(String, crate::registry::Version)]) -> bool {
    let mut wanted = (asked.iter())
        .filter(|(name, _)| locked.is(name))
        .map(|(_, version)| *version)
        .peekable();
    wanted.peek().is_some() && wanted.all(|v| locked.conflicts(v))
}

/// The registry's packages in the `@package.lock` in `root`.
fn releases(root: &Path) -> Vec<Locked> {
    (read_lock(root).into_iter())
        .filter(|l| l.name.is_some())
        .collect()
}

/// A package to build.
pub(crate) struct Step {
    pub found: Found,
    pub package: Package,
    /// The packages that use it, the program's by its name too: none for the program itself.
    pub used_by: Vec<String>,
}

/// The packages the program at `path` uses, and its own, in the order they're built: each after
/// the ones it uses.
pub(crate) fn in_build_order(root: &Path, options: &Options) -> Result<Vec<Step>, Vec<Error>> {
    use std::collections::HashMap;
    fn visit(
        found: Found,
        root: &Path,
        options: &Options,
        users: &mut HashMap<PathBuf, Vec<String>>,
        order: &mut Vec<Step>,
    ) -> Result<(), Vec<Error>> {
        // The program's by the path it was given, as what's wrong in it is said at that.
        let folder = match found.folder == crate::load::tidy(root) {
            true => root,
            false => &found.folder,
        };
        let Some(file) = package_file(folder) else {
            return Ok(());
        };
        let package = cached(&file, options)?;
        for used in dependencies(folder, root, options)? {
            let seen = users.contains_key(&used.folder);
            users
                .entry(used.folder.clone())
                .or_default()
                .push(package.name.clone());
            if !seen {
                visit(used, root, options, users, order)?;
            }
        }
        order.push(Step {
            found,
            package,
            used_by: Vec::new(),
        });
        Ok(())
    }
    let program = Found {
        name: String::new(),
        folder: crate::load::tidy(root),
        git: None,
    };
    let mut order = Vec::new();
    let mut users = HashMap::from([(program.folder.clone(), Vec::new())]);
    settle(root, root, options);
    visit(program, root, options, &mut users, &mut order)?;
    for step in &mut order {
        step.used_by = users.remove(&step.found.folder).unwrap_or_default();
    }
    Ok(order)
}

/// The commit `repo` is used at where a package says `at`: what the `@package.lock` in `root` says, or
/// `at` itself, which is one then.
pub(crate) fn commit_at(root: &Path, repo: &str, at: &str) -> String {
    locked(root, repo, at).unwrap_or_else(|| at.to_ascii_lowercase())
}

/// Runs the `build` of each package in `order` and compiles its C code, which that may have made, a package's after
/// those of the ones it uses: the `extern` pass of the build. For another system the C code is compiled, but no `build` is run: what one makes
/// is for the system som runs on.
pub(crate) fn run_steps(order: &[Step], toolchain: &crate::Toolchain) -> Result<(), Vec<Error>> {
    for Step { found, package, .. } in order {
        let steps = match toolchain.target.is_cross() {
            true => &[][..],
            false => &package.build[..],
        };
        for step in steps {
            let group = crate::extern_code::group_of(&package.name);
            let output = crate::timings::time_in(Some(&group), "run", || {
                std::process::Command::new(&step.program)
                    .args(&step.args)
                    .current_dir(found.folder.join(&step.folder))
                    .output()
            });
            let (status, text) = match output {
                Ok(out) if out.status.success() => continue,
                Ok(out) => {
                    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
                    text.push_str(&String::from_utf8_lossy(&out.stderr));
                    (out.status.to_string(), text)
                }
                Err(e) => (format!("can't run it: {e}"), String::new()),
            };
            return Err(vec![Error::Load(crate::LoadError::BuildFailed {
                file: found.folder.join(som_lang::PACKAGE_FILE),
                command: shown(step),
                status,
                output: text,
            })]);
        }
        if let Err(failure) = crate::extern_code::compile(&found.folder, package, toolchain) {
            return Err(vec![Error::Load(crate::LoadError::BuildFailed {
                file: found.folder.join(som_lang::PACKAGE_FILE),
                command: failure.command,
                status: failure.status,
                output: failure.output,
            })]);
        }
    }
    Ok(())
}

/// Runs what fetches, as a pass of the build: `fetch` for a package, or `clone` on the line of the
/// extern library `group` is.
fn timed<T>(group: Option<&str>, work: impl FnOnce() -> T) -> T {
    match group {
        Some(group) => crate::timings::time_in(Some(group), "clone", work),
        None => crate::timings::time("fetch", work),
    }
}

/// `place` with `patches` applied (unified diffs, relative to `folder`): a copy of it in the cache,
/// made once for these patches as they are now, since what's fetched is shared and never changed.
pub(crate) fn patched(
    place: &Path,
    folder: &Path,
    patches: &[PathBuf],
    group: &str,
) -> Result<PathBuf, String> {
    let mut files = Vec::new();
    // FNV-1a, so the same patches are the same folder for as long as there's a cache.
    let mut key: u64 = 0xcbf29ce484222325;
    let mut mix = |bytes: &[u8]| {
        for byte in bytes {
            key = (key ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
        }
    };
    mix(place.to_string_lossy().as_bytes());
    for patch in patches {
        let file = folder.join(patch);
        let text = std::fs::read(&file)
            .map_err(|e| format!("can't read the patch `{}`: {e}", patch.display()))?;
        mix(&text);
        // git applies it from another folder, where a relative path leads elsewhere.
        files.push(std::path::absolute(&file).unwrap_or(file));
    }
    let done = git_cache().join("patched").join(format!("{key:016x}"));
    if done.is_dir() {
        return Ok(done);
    }
    let _alone = alone(&done);
    // Another som did while this one waited.
    if done.is_dir() {
        return Ok(done);
    }
    let partial = done.with_extension("partial");
    let _ = std::fs::remove_dir_all(&partial);
    let made = crate::timings::time_in(Some(group), "patch", || {
        let made = copy_tree(place, &partial)
            .map_err(|e| format!("can't copy `{}`: {e}", place.display()));
        made.and_then(|()| {
            for (file, patch) in files.iter().zip(patches) {
                let shown = file.to_string_lossy();
                git(&["apply", "--whitespace=nowarn", &shown], Some(&partial))
                    .map_err(|e| format!("patch `{}` doesn't apply: {e}", patch.display()))?;
            }
            Ok(())
        })
    });
    if let Err(e) = made {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(e);
    }
    std::fs::rename(&partial, &done).map(|()| done).map_err(|e| e.to_string())
}

/// `from` and everything in it copied to `to`, but for a `.git`.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (path, name) = (entry.path(), entry.file_name());
        if name == ".git" {
            continue;
        }
        let target = to.join(&name);
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            link_to(&std::fs::read_link(&path)?, &target)?;
        } else if kind.is_dir() {
            copy_tree(&path, &target)?;
        } else {
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
pub(crate) fn link_to(place: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(place, link)
}

/// A folder's is a junction, as making a symbolic link takes rights most users don't have.
#[cfg(windows)]
pub(crate) fn link_to(place: &Path, link: &Path) -> std::io::Result<()> {
    // A link's place is from the folder it's in.
    let from_link = link.parent().map_or_else(|| place.to_path_buf(), |dir| dir.join(place));
    if place.is_absolute() && place.is_dir() {
        junction::create(place, link)
    } else if from_link.is_dir() {
        std::os::windows::fs::symlink_dir(place, link)
    } else {
        std::os::windows::fs::symlink_file(place, link)
    }
}

/// Removes the link at `link`, not what it's to.
pub(crate) fn unlink(link: &Path) -> std::io::Result<()> {
    // On Windows a link to a folder is removed as one.
    #[cfg(windows)]
    if std::fs::remove_dir(link).is_ok() {
        return Ok(());
    }
    std::fs::remove_file(link)
}

/// `step` as it's typed: `make -C vendor/cui`.
fn shown(step: &BuildStep) -> String {
    let mut words = vec![step.program.clone()];
    words.extend(
        step.args
            .iter()
            .map(|a| match a.is_empty() || a.contains(' ') {
                true => format!("{a:?}"),
                false => a.clone(),
            }),
    );
    words.join(" ")
}

/// Whether what's said of fetching is about the tag, branch or commit, not the repository.
pub(crate) fn blames_at(message: &str) -> bool {
    message.starts_with("cannot find tag or branch")
        || message.starts_with("no tag, branch or commit")
        || message.starts_with("cannot find commit")
}

/// Where a value of the `@package.som` at `file` is written, as text with its quotes: the last of
/// `find`, each looked for after the one before, so a value that's written twice is the one of the
/// dependency meant.
pub(crate) fn locate(file: &Path, options: &Options, find: &[String]) -> Option<som_base::Span> {
    let text = match options.overlay.get(file) {
        Some(text) => text.clone(),
        None => std::fs::read_to_string(file).ok()?,
    };
    let (mut from, mut found) = (0, None);
    for value in find {
        let quoted = format!("\"{value}\"");
        let at = from + text[from..].find(&quoted)?;
        found = Some(at..at + quoted.len());
        from = at + quoted.len();
    }
    let source = std::sync::Arc::new(som_base::Source::from_raw_at(text.as_str(), file));
    Some(som_base::Span::from_range(found?, source))
}

/// The name the `@package.som` in `folder` gives its package, if it has one that says.
pub(crate) fn name(folder: &Path, options: &Options) -> Option<String> {
    cached(&package_file(folder)?, options)
        .ok()
        .map(|package| package.name)
}

/// What the package in `folder` is called: by its `@package.som`, or as its folder is where that
/// doesn't say.
pub fn package_name(folder: &Path, options: &Options) -> String {
    name(folder, options).unwrap_or_else(|| {
        let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_path_buf());
        folder.file_name().map_or("program".into(), |name| name.to_string_lossy().into_owned())
    })
}

/// The package the `@package.som` at `file`, which says `text` now, was worked out to be, as
/// saved in its folder's `.build`; or worked out now and saved there, for the next process
/// that asks: working it out is checking it, after the standard library. `None` if it has
/// errors, for [`package`] to say.
fn saved_package(file: &Path, text: &str, options: &Options) -> Option<Package> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    // Unsaved changes are worked out each time.
    if options.overlay.contains_key(file) {
        return None;
    }
    let target = &options.toolchain.target;
    let folder = file.parent().unwrap_or(Path::new("."));
    let saved = crate::toolchain::build_dir(folder, target).join("package.text");
    let mut h = DefaultHasher::new();
    (crate::this_build(), env!("CARGO_PKG_VERSION")).hash(&mut h);
    (text, format!("{target:?}")).hash(&mut h);
    // What it can say is what the standard library's `Package` has.
    std_files().hash(&mut h);
    let stamp = format!("// som package {:016x}", h.finish());
    if !options.no_cache
        && let Ok(written) = std::fs::read_to_string(&saved)
        && let Some((first, rest)) = written.split_once('\n')
        && first == stamp
        && let Some(package) = read(rest)
    {
        return Some(package);
    }
    let written = package_text(file, options).ok()?;
    let package = read(&written)
        .unwrap_or_else(|| panic!("`Package::written` wrote what isn't read: {written:?}"));
    // Not being able to save it only means working it out again next time.
    let _ = std::fs::create_dir_all(saved.parent().unwrap_or(folder))
        .and_then(|()| std::fs::write(&saved, format!("{stamp}\n{written}")));
    Some(package)
}

/// The standard library's files, by path, size and time, read once: a change to one is
/// a change to what a package's `@package.som` can say. `None` if there's none.
fn std_files() -> &'static Option<Vec<(PathBuf, u64, Option<std::time::SystemTime>)>> {
    static FILES: std::sync::OnceLock<Option<Vec<(PathBuf, u64, Option<std::time::SystemTime>)>>> =
        std::sync::OnceLock::new();
    FILES.get_or_init(|| {
        fn walk(dir: &Path, files: &mut Vec<(PathBuf, u64, Option<std::time::SystemTime>)>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    if path
                        .file_name()
                        .is_some_and(|n| n != crate::toolchain::BUILD_DIR)
                    {
                        walk(&path, files);
                    }
                } else if load::is_source(&path)
                    && let Ok(meta) = entry.metadata()
                {
                    files.push((path, meta.len(), meta.modified().ok()));
                }
            }
        }
        let mut files = Vec::new();
        walk(crate::stdlib::root()?, &mut files);
        files.sort();
        Some(files)
    })
}

/// [`package`], worked out once for each file's text and system: the loader asks again for
/// each library it declares, and loads a program more than once.
fn cached(file: &Path, options: &Options) -> Result<Package, Vec<Error>> {
    use std::collections::HashMap;
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::sync::Mutex;
    static CACHE: Mutex<Option<HashMap<u64, Package>>> = Mutex::new(None);
    let text = match options.overlay.get(file) {
        Some(text) => text.clone(),
        None => std::fs::read_to_string(file).unwrap_or_default(),
    };
    let mut h = DefaultHasher::new();
    (file, &text, format!("{:?}", options.toolchain.target)).hash(&mut h);
    let key = h.finish();
    if let Some(package) = CACHE
        .lock()
        .ok()
        .and_then(|c| c.as_ref()?.get(&key).cloned())
    {
        return Ok(package);
    }
    let package = match saved_package(file, &text, options) {
        Some(package) => package,
        None => package(file, options).map_err(|failed| failed.errors)?,
    };
    if let Ok(mut cache) = CACHE.lock() {
        cache
            .get_or_insert_with(HashMap::new)
            .insert(key, package.clone());
    }
    Ok(package)
}

/// Where the git repository `url` is, at the tag, branch or commit `at`: at the commit the
/// `@package.lock` in `root` says, or else the one `at` is now, which it then says from then
/// on. Each commit is cloned into the cache once, and used as it is after. `url` is
/// `host/owner/repo`, then the folder in it, if the package is one of several there:
/// `github.com/Somfic/som-libs/json`.
pub(crate) fn fetch(url: &str, at: &str, root: &Path) -> Result<(PathBuf, String), String> {
    fetch_in(url, at, root, None)
}

/// [`fetch`], as steps of `group`, the line of an extern library in the build's progress, if it's
/// for one: `clone` of it, not `fetch` of the build.
pub(crate) fn fetch_in(
    url: &str,
    at: &str,
    root: &Path,
    group: Option<&str>,
) -> Result<(PathBuf, String), String> {
    let bare = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .trim_end_matches('/');
    let parts: Vec<&str> = bare.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 3 {
        return Err(format!(
            "cannot find repository `{url}`: say it as `host/owner/repo`, then the folder in it if only that is wanted"
        ));
    }
    if at.is_empty() {
        return Err("no tag, branch or commit: say which".to_string());
    }
    let (repo, inside) = parts.split_at(3);
    let remote = format!("https://{}", repo.join("/"));
    let repo = repo.join("/");
    let commit = match locked(root, &repo, at) {
        Some(commit) => commit,
        // A commit, written whole, is always the same one.
        None if is_commit(at) => at.to_ascii_lowercase(),
        None => {
            let commit = timed(group, || commit_of(&remote, at))?;
            lock(root, &repo, at, &commit)?;
            commit
        }
    };
    let checkout = checkout_of(&repo, &commit);
    if !checkout.is_dir() {
        timed(group, || clone(&remote, &commit, &checkout))?;
    }
    let place = inside.iter().fold(checkout, |p, s| p.join(s));
    match place.is_dir() {
        true => Ok((place, repo)),
        false => Err(format!(
            "cannot find folder `{}`: in the repository",
            inside.join("/")
        )),
    }
}

/// Where `commit` of `repo` is fetched to.
pub(crate) fn checkout_of(repo: &str, commit: &str) -> PathBuf {
    let clean = |s: &str| s.replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '.', "_");
    git_cache()
        .join(repo.split('/').map(clean).collect::<Vec<_>>().join("/"))
        .join(commit)
}

/// Where fetched repositories are kept: `$SOM_CACHE/git`, or `~/.cache/som/git`.
fn git_cache() -> PathBuf {
    cache().join("git")
}

/// Where what's fetched is kept: `$SOM_CACHE`, or `~/.cache/som`.
pub(crate) fn cache() -> PathBuf {
    match std::env::var_os("SOM_CACHE") {
        Some(cache) => PathBuf::from(cache),
        None => {
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
            PathBuf::from(home.unwrap_or_default())
                .join(".cache")
                .join("som")
        }
    }
}

/// Runs git with `args`, in `dir` if there's one: what it printed, or why it couldn't.
pub(crate) fn git(args: &[&str], dir: Option<&Path>) -> Result<String, String> {
    git_within(args, dir, std::time::Duration::from_secs(10 * 60))
}

/// [`git`], stopped if it takes longer than `limit`. It never asks for a login: a repository
/// that needs one, or isn't there (a host says the same of both), is an error.
fn git_within(
    args: &[&str],
    dir: Option<&Path>,
    limit: std::time::Duration,
) -> Result<String, String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut command = std::process::Command::new("git");
    command
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let mut child = command.spawn().map_err(|e| format!("can't run git: {e}"))?;
    // What it prints is read as it goes, on threads of their own, or a full pipe would stop it.
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        pipe.map(|mut pipe| {
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = pipe.read_to_string(&mut text);
                text
            })
        })
    };
    let out = read(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err = read(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > limit => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("git took longer than {} s", limit.as_secs()));
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(20)),
            Err(e) => return Err(format!("can't run git: {e}")),
        }
    };
    let out = out.map_or_else(String::new, |t| t.join().unwrap_or_default());
    let err = err.map_or_else(String::new, |t| t.join().unwrap_or_default());
    match status.success() {
        true => Ok(out),
        false => Err(explained(err.lines().next().unwrap_or("git failed"))),
    }
}

/// What a repository can't be asked says when it isn't there, or needs a login: a host says the same of both.
const NEEDS_LOGIN: &str = "it isn't there, or it needs a login";

/// A repository that can't be asked, as a message: `repo` is `host/owner/repo`.
fn unreachable(repo: &str, said: &str) -> String {
    match said == NEEDS_LOGIN {
        true => format!("cannot find repository `{repo}`: {said}"),
        false => format!("cannot reach `{repo}`: {said}"),
    }
}

/// What git said, as it means: a host says a repository that isn't there needs a login.
fn explained(said: &str) -> String {
    let said = said.trim_start_matches("fatal: ").trim();
    if said.contains("could not read Username")
        || said.contains("terminal prompts disabled")
        || said.contains("Repository not found")
    {
        return NEEDS_LOGIN.to_string();
    }
    if said.contains("Could not resolve host")
        || said.contains("unable to access") && said.contains("resolve")
    {
        return "the host can't be reached".to_string();
    }
    said.to_string()
}

/// The commit tag, branch or commit `at` of `remote` is now, asking it: a tag before a branch
/// of the same name. A commit is written whole, as only a tag or branch can be asked for.
fn commit_of(remote: &str, at: &str) -> Result<String, String> {
    let refs = git(&["ls-remote", remote, at], None)
        .map_err(|e| unreachable(remote.trim_start_matches("https://"), &e))?;
    let named = |name: &str| {
        (refs.lines())
            .filter_map(|line| line.split_once('\t'))
            .find(|(_, r)| *r == name)
            .map(|(commit, _)| commit.to_string())
    };
    let tag = format!("refs/tags/{at}");
    let found = named(&format!("{tag}^{{}}"))
        .or_else(|| named(&tag))
        .or_else(|| named(&format!("refs/heads/{at}")));
    match found {
        Some(commit) => Ok(commit),
        None => {
            let repo = remote.trim_start_matches("https://");
            let names = remote_refs(remote)
                .map(|refs| ref_names(&refs))
                .unwrap_or_default();
            Err(no_such_ref(repo, at, &names))
        }
    }
}

/// The names of the tags and branches of `refs`.
fn ref_names(refs: &[(String, String)]) -> Vec<String> {
    let name = |r: &str| {
        r.strip_prefix("refs/tags/")
            .or_else(|| r.strip_prefix("refs/heads/"))
            .map(str::to_string)
    };
    refs.iter().filter_map(|(_, r)| name(r)).collect()
}

/// That `repo` has no tag or branch `at`, as a message: with the one that is close, if there is one.
fn no_such_ref(repo: &str, at: &str, names: &[String]) -> String {
    match som_base::diagnostics::closest_match(at, names, 2) {
        Some(close) => format!("cannot find tag or branch `{at}`: did you mean `{close}`?"),
        None if at.chars().all(|c| c.is_ascii_hexdigit()) && at.len() >= 7 => {
            format!(
                "cannot find tag or branch `{at}`: a commit is written whole, all 40 characters"
            )
        }
        None => format!("cannot find tag or branch `{at}`: in {repo}"),
    }
}

/// Whether `at` is a commit, written whole.
fn is_commit(at: &str) -> bool {
    at.len() == 40 && at.chars().all(|c| c.is_ascii_hexdigit())
}

/// Waits until no other som is making `place`, and has any other wait for this one, until what's given back is dropped or
/// this som ends, however it does. If the lock can't be made there's no waiting: what's made is what was going to be.
pub(crate) fn alone(place: &Path) -> Option<std::fs::File> {
    let lock = place.with_extension("lock");
    std::fs::create_dir_all(lock.parent()?).ok()?;
    let file = std::fs::File::options().create(true).truncate(false).write(true).open(lock).ok()?;
    file.lock().ok()?;
    Some(file)
}

/// Clones `commit` of `remote` into `into`: only that commit, or the whole history if
/// `remote` won't give it alone. Into a folder beside it first, so a clone that fails leaves
/// nothing behind.
fn clone(remote: &str, commit: &str, into: &Path) -> Result<(), String> {
    let _alone = alone(into);
    // Another som did while this one waited.
    if into.is_dir() {
        return Ok(());
    }
    let partial = into.with_extension("partial");
    let _ = std::fs::remove_dir_all(&partial);
    std::fs::create_dir_all(&partial).map_err(|e| e.to_string())?;
    let target = partial.to_string_lossy().into_owned();
    let alone = git(&["init", "--quiet", &target], None)
        .and_then(|_| {
            git(
                &["fetch", "--quiet", "--depth", "1", remote, commit],
                Some(&partial),
            )
        })
        .and_then(|_| git(&["checkout", "--quiet", "FETCH_HEAD"], Some(&partial)));
    if alone.is_err() {
        let _ = std::fs::remove_dir_all(&partial);
        let whole = git(&["clone", "--quiet", remote, &target], None)
            .and_then(|_| git(&["checkout", "--quiet", commit], Some(&partial)));
        if let Err(e) = whole {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(match e == NEEDS_LOGIN {
                true => unreachable(remote.trim_start_matches("https://"), &e),
                false => format!(
                    "cannot fetch `{}` at `{}`: {e}",
                    remote.trim_start_matches("https://"),
                    &commit[..commit.len().min(10)]
                ),
            });
        }
    }
    std::fs::rename(&partial, into).map_err(|e| e.to_string())
}

/// A git repository's commit, as `@package.lock` says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Locked {
    /// `host/owner/repo`.
    pub repo: String,
    /// The tag or branch the packages from it are used at, or the commit.
    pub at: String,
    pub commit: String,
    /// The registry's package this is a version of, at the tag of that version.
    pub name: Option<String>,
}

impl Locked {
    fn release(name: &str, release: crate::registry::Release) -> Locked {
        Locked {
            repo: release.repo,
            at: format!("v{}", release.version),
            commit: release.commit,
            name: Some(name.to_string()),
        }
    }

    /// Whether it's the registry's package `name`.
    fn is(&self, name: &str) -> bool {
        self.name.as_deref() == Some(name)
    }

    fn version(&self) -> Option<crate::registry::Version> {
        crate::registry::Version::read(self.at.strip_prefix('v')?)
    }

    /// Whether neither this version nor `asked` does for the other.
    fn conflicts(&self, asked: crate::registry::Version) -> bool {
        self.version()
            .is_some_and(|has| !has.does_for(asked) && !asked.does_for(has))
    }
}

/// What the `@package.lock` in `root` says: empty if there's none.
pub fn read_lock(root: &Path) -> Vec<Locked> {
    let text = std::fs::read_to_string(root.join(som_lang::LOCK_FILE)).unwrap_or_default();
    (text.lines())
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut words = line.split(' ').map(unescaped);
            Some(Locked {
                repo: words.next()?,
                at: words.next()?,
                commit: words.next()?,
                name: words.next(),
            })
        })
        .collect()
}

/// `locked` as `@package.lock` is written: a line for each repository and tag or branch, in
/// order, after one saying what it is.
fn written_lock(locked: &[Locked]) -> String {
    let mut text = String::from(
        "# the commit each git package is fetched at: `som package update` fetches them anew\n",
    );
    for l in locked {
        text.push_str(&format!(
            "{} {} {}{}\n",
            escaped(&l.repo),
            escaped(&l.at),
            escaped(&l.commit),
            (l.name.as_ref()).map_or(String::new(), |name| format!(" {}", escaped(name)))
        ));
    }
    text
}

/// Writes `locked` as the `@package.lock` in `root`.
pub(crate) fn write_lock(root: &Path, locked: &[Locked]) -> Result<(), String> {
    let file = root.join(som_lang::LOCK_FILE);
    std::fs::write(&file, written_lock(locked))
        .map_err(|e| format!("can't write `{}`: {e}", file.display()))
}

/// The `@package.local` that goes for the program in `root`: its own, or that of the nearest
/// folder above that has one.
pub(crate) fn local_file(root: &Path) -> Option<PathBuf> {
    (crate::load::tidy(root).ancestors())
        .map(|folder| folder.join(som_lang::LOCAL_FILE))
        .find(|file| file.is_file())
}

/// Where the package of the git repository `url` is, if a `@package.local` says it's used from a
/// folder of this computer: `github.com/owner/repo ../repo`, a line for each repository, the
/// folder relative to the file, and `#` before a comment. It goes for every package of the program
/// that uses it, whichever tag or branch each says.
pub fn linked(url: &str, root: &Path) -> Option<Result<PathBuf, String>> {
    let repo = repo_of(url)?;
    let file = local_file(root)?;
    let text = std::fs::read_to_string(&file).ok()?;
    let written = (text.lines().map(str::trim))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once(char::is_whitespace))
        .find(|(of, _)| repo_of(of).as_ref() == Some(&repo))
        .map(|(_, folder)| folder.trim())?;
    let folder = crate::load::tidy(&file.parent()?.join(written));
    if !folder.is_dir() {
        return Some(Err(format!(
            "cannot find folder `{written}`: where `{}` says `{repo}` is",
            file.display()
        )));
    }
    let place = folder_in(url).fold(folder, |place, part| place.join(part));
    Some(match place.is_dir() {
        true => Ok(place),
        false => Err(format!(
            "cannot find folder `{}`: where `{}` says `{repo}` is",
            place.display(),
            file.display()
        )),
    })
}

/// The parts of the folder in its repository that a git `url` goes on to.
fn folder_in(url: &str) -> impl Iterator<Item = &str> {
    (url.split_once("://").map_or(url, |(_, rest)| rest))
        .split('/')
        .filter(|part| !part.is_empty())
        .skip(3)
}

/// The commit the `@package.lock` in `root` says `repo` is at for `at`.
fn locked(root: &Path, repo: &str, at: &str) -> Option<String> {
    (read_lock(root).into_iter())
        .find(|l| l.repo == repo && l.at == at)
        .map(|l| l.commit)
}

static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Says in the `@package.lock` in `root` that the program has `release`, and no other version of it.
fn lock_release(root: &Path, release: &Locked) -> Result<(), String> {
    let _writing = WRITING.lock();
    let mut locked = read_lock(root);
    locked.retain(|l| l.name != release.name);
    locked.push(release.clone());
    locked.sort_by(|a, b| (&a.repo, &a.at).cmp(&(&b.repo, &b.at)));
    write_lock(root, &locked)
}

/// Takes `stale` out of the `@package.lock` in `root`.
fn forget(root: &Path, stale: &[Locked]) -> Result<(), String> {
    let _writing = WRITING.lock();
    let mut locked = read_lock(root);
    locked.retain(|l| !stale.contains(l));
    write_lock(root, &locked)
}

/// Says in the `@package.lock` in `root` that `repo` is at `commit` for `at`.
fn lock(root: &Path, repo: &str, at: &str, commit: &str) -> Result<(), String> {
    let _writing = WRITING.lock();
    let mut locked = read_lock(root);
    if locked.iter().any(|l| l.repo == repo && l.at == at) {
        return Ok(());
    }
    locked.push(Locked {
        repo: repo.to_string(),
        at: at.to_string(),
        commit: commit.to_string(),
        name: None,
    });
    locked.sort_by(|a, b| (&a.repo, &a.at).cmp(&(&b.repo, &b.at)));
    write_lock(root, &locked)
}

/// `a b` as `a\sb`: what [`unescaped`] reads back.
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace(' ', "\\s")
}

/// A repository whose commit `som package update` changed: `from` none if it's new, `to` none if
/// nothing uses it any more.
#[derive(Debug, Clone, PartialEq)]
pub struct Updated {
    /// Its repository and the tag or branch, or the registry's package.
    pub what: String,
    /// The commit, as short as it's shown, or the version.
    pub from: Option<String>,
    pub to: Option<String>,
}

/// Fetches the git packages the program at `path` uses, and the C code they're built with, anew: each at the commit its tag or
/// branch is at now, or for the registry's the newest version that breaks nothing, said in its `@package.lock`. With `names`, only those packages (and
/// any other from the same repository and tag or branch); without, every one, and the lock
/// then says nothing of the ones nothing uses. If one can't be fetched, the lock is left as
/// it was.
pub fn update(
    path: &Path,
    toolchain: &crate::Toolchain,
    names: &[String],
) -> Result<Vec<Updated>, Vec<Error>> {
    let root = load::program_folder(path);
    let before = read_lock(&root);
    let asked = match names.is_empty() {
        true => Vec::new(),
        false => updated_by_name(&root, toolchain, names)?,
    };
    let kept: Vec<Locked> = match names.is_empty() {
        // One that's used from a folder keeps its commit, for when it no longer is.
        true => (before.iter())
            .filter(|l| linked(&l.repo, &root).is_some())
            .cloned()
            .collect(),
        false => (before.iter())
            .filter(|l| {
                !asked
                    .iter()
                    .any(|(repo, at)| *repo == l.repo && *at == l.at)
            })
            .cloned()
            .collect(),
    };
    // The registry's go to the newest version that breaks nothing, not back to the lowest.
    let mut kept = kept;
    let left: Vec<&Locked> = before.iter().filter(|l| !kept.contains(l)).collect();
    for l in left {
        if let (Some(name), Some(version)) = (&l.name, l.version()) {
            let newest = crate::registry::newest(name, version);
            let newest = newest.map_err(|message| vec![bad(&root, message)])?;
            kept.push(Locked::release(name, newest));
        }
    }
    let _ = std::fs::remove_file(root.join(som_lang::LOCK_FILE));
    if !kept.is_empty() {
        write_lock(&root, &kept).map_err(|message| vec![bad(&root, message)])?;
    }
    // One only found by loading, as a newer version of another uses it or the program asks for another line of it, is
    // at its lowest: it's raised and the packages are found again. Versions only go up, so that ends.
    let failed = loop {
        let (_, errors) = load::load(path, toolchain);
        let failed: Vec<Error> = (errors.into_iter())
            .filter(|e| {
                matches!(
                    e,
                    crate::LoadError::BadDependency { .. } | crate::LoadError::Package(_)
                )
            })
            .map(Error::Load)
            .collect();
        if !failed.is_empty() {
            break failed;
        }
        let updated = |l: &Locked| match names.is_empty() {
            true => linked(&l.repo, &root).is_none(),
            false => asked.iter().any(|(repo, _)| *repo == l.repo),
        };
        match raised(read_lock(&root), updated) {
            Ok(None) => break Vec::new(),
            Ok(Some(newer)) => {
                if let Err(message) = write_lock(&root, &newer) {
                    break vec![bad(&root, message)];
                }
            }
            Err(message) => break vec![bad(&root, message)],
        }
    };
    if !failed.is_empty() {
        if !before.is_empty() {
            let _ = write_lock(&root, &before);
        }
        return Err(failed);
    }
    let mut after = read_lock(&root);
    if names.is_empty() {
        let options = Options {
            toolchain: toolchain.clone(),
            ..Default::default()
        };
        let used = all_used(&root, &options)?;
        after.retain(|l| {
            let is = |(repo, at): &(String, String)| *repo == l.repo && *at == l.at;
            l.name.is_none()
                || linked(&l.repo, &root).is_some()
                || used.iter().filter_map(|u| u.git.as_ref()).any(is)
        });
        write_lock(&root, &after).map_err(|message| vec![bad(&root, message)])?;
    }
    // A version of the registry's says which it is, where a commit of a branch says nothing else.
    let commit = |locks: &[Locked], l: &Locked| {
        (locks.iter())
            .find(|o| match &l.name {
                Some(name) => o.is(name),
                None => o.name.is_none() && o.repo == l.repo && o.at == l.at,
            })
            .map(says)
    };
    let changed = (after.iter())
        .map(|l| (l, commit(&before, l), Some(says(l))))
        .chain(
            before
                .iter()
                .filter(|l| commit(&after, l).is_none())
                .map(|l| (l, Some(says(l)), None)),
        )
        .filter(|(_, from, to)| from != to)
        .map(|(l, from, to)| Updated {
            what: match &l.name {
                Some(name) => name.clone(),
                None => format!("{} {}", l.repo, l.at),
            },
            from,
            to,
        });
    Ok(changed.collect())
}

/// Which version `locked` is of the registry's package, or which commit.
fn says(locked: &Locked) -> String {
    match locked.version() {
        Some(version) if locked.name.is_some() => version.to_string(),
        _ => locked.commit[..locked.commit.len().min(10)].to_string(),
    }
}

/// `host/owner/repo` of a git `url`, which may go on to a folder in it.
pub(crate) fn repo_of(url: &str) -> Option<String> {
    let bare = url
        .split_once("://")
        .map_or(url, |(_, rest)| rest)
        .trim_end_matches('/');
    let parts: Vec<&str> = bare.split('/').filter(|p| !p.is_empty()).collect();
    Some(parts.get(..3)?.join("/"))
}

/// What C code is called when it says nothing: the last part of its `url`, `stb`.
fn repo_name(url: &str) -> String {
    url.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Every package the program in `root` uses, those its packages use too, and the C code they're
/// built with.
fn all_used(root: &Path, options: &Options) -> Result<Vec<Found>, Vec<Error>> {
    let mut used: Vec<Found> = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for found in dependencies(&folder, root, options)? {
            if !used.iter().any(|u| u.folder == found.folder) {
                folders.push(found.folder.clone());
                used.push(found);
            }
        }
        // The C code a package is built with is asked for by its library's name, `stb`: with no
        // folder, as it isn't a package a program could find.
        if let Some(file) = package_file(&folder) {
            for used_code in cached(&file, options)?.uses {
                let Dependency::Extern(code) = used_code else {
                    continue;
                };
                if let Some(repo) = repo_of(&code.url) {
                    used.push(Found {
                        name: code.name,
                        folder: PathBuf::new(),
                        git: Some((repo, code.at)),
                    });
                }
            }
        }
    }
    Ok(used)
}

/// The C libraries that have to be installed for the package in `root`, as Homebrew calls them: those it says, and
/// those the packages it uses say, each once and in order.
pub fn system_libraries(
    root: &Path,
    toolchain: &crate::Toolchain,
) -> Result<Vec<String>, Vec<Error>> {
    let options = Options {
        toolchain: toolchain.clone(),
        ..Default::default()
    };
    let mut names = std::collections::BTreeSet::new();
    let used = all_used(root, &options)?;
    // C code has no folder: it's no package.
    let folders = used.iter().map(|found| found.folder.as_path());
    let folders = folders.filter(|folder| !folder.as_os_str().is_empty());
    for folder in std::iter::once(root).chain(folders) {
        if let Some(file) = package_file(folder) {
            let package = cached(&file, &options)?;
            names.extend(systems_of(&package).map(|system| system.brew.clone()));
        }
    }
    Ok(names.into_iter().collect())
}

fn systems_of(package: &Package) -> impl Iterator<Item = &SystemLibrary> {
    package.uses.iter().filter_map(|used| match used {
        Dependency::System(library) => Some(library),
        _ => None,
    })
}

/// What Homebrew calls `library`, if the package the file of `span` is in says it has to be installed: for
/// an error there that it isn't found. `None` for a system Homebrew isn't for.
pub(crate) fn installed_by(
    library: Option<&str>,
    span: &som_base::Span,
    toolchain: &crate::Toolchain,
) -> Option<String> {
    if !matches!(toolchain.target.os(), Os::MacOs | Os::Linux) {
        return None;
    }
    let options = Options {
        toolchain: toolchain.clone(),
        ..Default::default()
    };
    let file = (Path::new(span.source.identifier()).ancestors().skip(1)).find_map(|folder| {
        match folder.as_os_str().is_empty() {
            true => package_file(Path::new(".")),
            false => package_file(folder),
        }
    })?;
    let package = cached(&file, &options).ok()?;
    systems_of(&package)
        .find(|system| Some(system.library.as_str()) == library)
        .map(|system| system.brew.clone())
}

/// How to get what Homebrew calls `brew`, for a header or library that isn't found.
pub(crate) fn install_hint(brew: &str) -> som_base::Message {
    msg![
        "it has to be installed: ",
        m::command(format!("brew install {brew}"))
    ]
}

/// What's wrong with what `library` is called, and which of its names is: `use` says `name`, and `brew` is given to
/// `brew install`, so it's a name and no option, path or other command.
fn misnamed(library: &SystemLibrary) -> Option<(String, String)> {
    let SystemLibrary { name, brew, .. } = library;
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    if !name.starts_with(|c: char| word(c) && !c.is_ascii_digit()) || !name.chars().all(word) {
        let message = format!(
            "`use` can't say `{name}`: it's a name of letters, digits and `_`, and `brew` is what Homebrew calls it"
        );
        return Some((name.clone(), message));
    }
    // `system("SDL3")` says nothing of Homebrew: it has no capitals.
    let plain = |c: char| c.is_ascii_alphanumeric();
    let good = brew.starts_with(plain) && brew.chars().all(|c| plain(c) || "@+._-".contains(c));
    (!good).then(|| (brew.clone(), format!("Homebrew has nothing called `{brew}`: it's as `wgpu-native`")))
}

/// `locked` with the registry's packages `updated` says at the newest version that breaks nothing, or none if they are.
fn raised(mut locked: Vec<Locked>, updated: impl Fn(&Locked) -> bool) -> Result<Option<Vec<Locked>>, String> {
    let mut any = false;
    for l in locked.iter_mut().filter(|l| updated(l)) {
        if let (Some(name), Some(version)) = (l.name.clone(), l.version()) {
            let newest = Locked::release(&name, crate::registry::newest(&name, version)?);
            any |= newest != *l;
            *l = newest;
        }
    }
    Ok(any.then_some(locked))
}

/// The repositories and tags or branches the packages `names` are from: each one the
/// program in `root` uses, or its packages do.
fn updated_by_name(
    root: &Path,
    toolchain: &crate::Toolchain,
    names: &[String],
) -> Result<Vec<(String, String)>, Vec<Error>> {
    let options = Options {
        toolchain: toolchain.clone(),
        ..Default::default()
    };
    settle(root, root, &options);
    let used = all_used(root, &options)?;
    let mut asked = Vec::new();
    let mut errors = Vec::new();
    for name in names {
        let named: Vec<&Found> = used.iter().filter(|u| u.name == *name).collect();
        let message = match named.is_empty() {
            true => {
                let mut all: Vec<&str> = used.iter().map(|u| u.name.as_str()).collect();
                all.sort();
                all.dedup();
                match all.is_empty() {
                    true => format!("there's no package `{name}`: it uses none"),
                    false => format!("there's no package `{name}`: it uses {}", all.join(", ")),
                }
            }
            false if named.iter().all(|u| u.git.is_none()) => {
                format!(
                    "`{name}` is a local package: it's used as its folder is, and there's nothing to fetch"
                )
            }
            false => {
                asked.extend(named.iter().filter_map(|u| u.git.clone()));
                continue;
            }
        };
        errors.push(bad(root, message));
    }
    match errors.is_empty() {
        true => Ok(asked),
        false => Err(errors),
    }
}

/// That the program in `root`'s `@package.som` uses a package that can't be found, and why.
fn bad(root: &Path, message: String) -> Error {
    Error::Load(crate::LoadError::BadDependency {
        file: root.join(som_lang::PACKAGE_FILE),
        message,
        span: None,
    })
}

/// The version of the registry's package `name` the program in `root` has, as its `@package.lock` says,
/// and whether it's been fetched.
pub fn version_of(name: &str, root: &Path) -> Option<(String, bool)> {
    let locked = read_lock(root).into_iter().find(|l| l.is(name))?;
    let fetched = checkout_of(&locked.repo, &locked.commit).is_dir();
    Some((says(&locked), fetched))
}

/// Where a git package the program in `root` uses is: the commit its `@package.lock` says
/// (or `at`, a commit written whole), and whether that's been fetched. None if it says
/// none, or `url` isn't a repository.
pub fn pinned(url: &str, at: &str, root: &Path) -> Option<(String, bool)> {
    let repo = repo_of(url)?;
    let commit =
        locked(root, &repo, at).or_else(|| is_commit(at).then(|| at.to_ascii_lowercase()))?;
    let fetched = checkout_of(&repo, &commit).is_dir();
    Some((commit, fetched))
}

/// The C libraries the `@package.som` in `folder` says its package uses, built with it or installed, for `use
/// jolt`. `None` if there's no `@package.som`, or it has errors.
pub(crate) fn externs(folder: &Path, options: &Options) -> Option<Vec<UsedLibrary>> {
    let package = cached(&package_file(folder)?, options).ok()?;
    let mut found: Vec<UsedLibrary> = Vec::new();
    // One library can be made of several repositories: its header is the one any of them says.
    let said = |name: &str| {
        package.uses.iter().find_map(|used| match used {
            Dependency::Extern(code) if code.name == name && !code.header.is_empty() => {
                Some(code.header.clone())
            }
            _ => None,
        })
    };
    for used in &package.uses {
        let library = match used {
            Dependency::Extern(code) => UsedLibrary {
                name: code.name.clone(),
                header: said(&code.name).unwrap_or_else(|| format!("{}.h", code.name)),
                library: code.name.clone(),
            },
            Dependency::System(system) => UsedLibrary {
                name: system.name.clone(),
                header: system.header.clone(),
                library: system.library.clone(),
            },
            _ => continue,
        };
        if !found.iter().any(|l| l.name == library.name) {
            found.push(library);
        }
    }
    Some(found)
}

/// What's wrong with what the `@package.som` at `file` says its package uses, as the editor shows it
/// while it's written, without fetching what isn't needed: a folder that isn't there, a repository
/// that isn't, a tag or branch it hasn't, a file the package says it has, and, of what's been
/// fetched already, a pattern that matches nothing in it. A repository is asked about once in a few
/// minutes (`git ls-remote`), whatever's typed in the meantime.
pub(crate) fn verify(file: &Path, options: &Options) -> Vec<Error> {
    let Ok(package) = cached(file, options) else {
        return Vec::new();
    };
    let folder = match file.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let mut errors = Vec::new();
    let mut say = |find: Vec<String>, message: String| {
        let span = locate(file, options, &find);
        errors.push(Error::Load(crate::LoadError::BadDependency {
            file: file.to_path_buf(),
            message,
            span,
        }));
    };
    for used in &package.uses {
        match used {
            Dependency::Local(path) => {
                if !crate::load::tidy(&folder.join(path)).is_dir() {
                    let message = format!(
                        "cannot find folder `{}`: relative to the `@package.som`",
                        path.display()
                    );
                    say(vec![path.display().to_string()], message);
                }
            }
            Dependency::Git { url, at } => {
                let problem = match linked(url, folder) {
                    Some(place) => place.err().map(|message| (false, message)),
                    None => remote_problem(url, at, folder),
                };
                if let Some((at_wrong, message)) = problem {
                    let find = if at_wrong {
                        vec![url.clone(), at.clone()]
                    } else {
                        vec![url.clone()]
                    };
                    say(find, message);
                }
            }
            Dependency::Registry { name, version } => {
                if let Err(message) = crate::registry::lowest(name, version) {
                    let find = match crate::registry::blames_version(&message) {
                        true => vec![name.clone(), version.clone()],
                        false => vec![name.clone()],
                    };
                    say(find, message);
                }
            }
            Dependency::System(library) => {
                if let Some((name, message)) = misnamed(library) {
                    say(vec![name], message);
                }
            }
            Dependency::Extern(code) => {
                if let Some((at_wrong, message)) = remote_problem(&code.url, &code.at, folder) {
                    let find = if at_wrong {
                        vec![code.url.clone(), code.at.clone()]
                    } else {
                        vec![code.url.clone()]
                    };
                    say(find, message);
                }
                let mut missing = crate::extern_code::missing_patches(folder, code);
                // The others may be what its `build` makes.
                if package.build.is_empty() {
                    missing.extend(crate::extern_code::missing_glue(folder, code));
                    if let Some(place) = cached_checkout(&code.url, &code.at, folder) {
                        missing.extend(crate::extern_code::missing_in(&place, code));
                    }
                }
                for (value, message) in missing {
                    say(vec![code.url.clone(), value], message);
                }
            }
        }
    }
    errors
}

/// Where the repository `url` is, at `at`, if it's been fetched, and no network says so: at the
/// commit the `@package.lock` in `root` says, or the commit `at` is.
fn cached_checkout(url: &str, at: &str, root: &Path) -> Option<PathBuf> {
    let repo = repo_of(url)?;
    let commit =
        locked(root, &repo, at).or_else(|| is_commit(at).then(|| at.to_ascii_lowercase()))?;
    let place = folder_in(url).fold(checkout_of(&repo, &commit), |p, s| p.join(s));
    place.is_dir().then_some(place)
}

/// What's wrong with the repository `url` and the tag, branch or commit `at` of it, and whether it's
/// `at` that's wrong. Nothing if it's fetched already.
fn remote_problem(url: &str, at: &str, root: &Path) -> Option<(bool, String)> {
    let Some(repo) = repo_of(url) else {
        return Some((
            false,
            format!(
                "cannot find repository `{url}`: say it as `host/owner/repo`, then the folder in it if only that is wanted"
            ),
        ));
    };
    if at.is_empty() {
        return Some((true, "no tag, branch or commit: say which".into()));
    }
    if cached_checkout(url, at, root).is_some() {
        return None;
    }
    let remote = format!("https://{repo}");
    let refs = match remote_refs(&remote) {
        Ok(refs) => refs,
        Err(message) => return Some((false, unreachable(&repo, &message))),
    };
    if is_commit(at) {
        // Written whole, it needn't be one of the refs: fetching it says.
        let commit = at.to_ascii_lowercase();
        if refs.iter().any(|(c, _)| *c == commit) {
            return None;
        }
        return fetch(url, at, root).err().map(|message| (true, message));
    }
    let names = ref_names(&refs);
    if names.iter().any(|n| n == at) {
        return None;
    }
    Some((true, no_such_ref(&repo, at, &names)))
}

/// The commit and name of each tag and branch of `remote`: asked once in a few minutes, and what
/// can't be asked, once too.
fn remote_refs(remote: &str) -> Result<Vec<(String, String)>, String> {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    type Known = HashMap<String, (Instant, Result<Vec<(String, String)>, String>)>;
    static REFS: Mutex<Option<Known>> = Mutex::new(None);
    const FOR: Duration = Duration::from_secs(5 * 60);
    if let Some((when, known)) = REFS
        .lock()
        .ok()
        .and_then(|r| r.as_ref()?.get(remote).cloned())
        && when.elapsed() < FOR
    {
        return known;
    }
    let asked = git_within(
        &["ls-remote", "--heads", "--tags", remote],
        None,
        Duration::from_secs(20),
    )
    .map(|text| {
        (text.lines())
            .filter_map(|line| line.split_once('\t'))
            .map(|(commit, name)| (commit.to_string(), name.trim_end_matches("^{}").to_string()))
            .collect::<Vec<_>>()
    });
    if let Ok(mut known) = REFS.lock() {
        known
            .get_or_insert_with(HashMap::new)
            .insert(remote.to_string(), (Instant::now(), asked.clone()));
    }
    asked
}
