//! `@package.som`: what a package is, worked out while compiling. The file is checked after
//! the standard library alone, `@package text` is run, and what `Package`'s `written` prop
//! wrote is read back here.

use std::path::{Path, PathBuf};

use crate::{Error, Failed, Options, Session, Warning, check_loaded_on, load};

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

/// A program that builds a package's C libraries, run from `folder`: `make -C libs/cui`.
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
    /// C code of a git repository, compiled with the package.
    Extern(ExternCode),
}

/// Whether `file` is a package's `@package.som`.
pub fn is_package_file(file: &Path) -> bool {
    file.file_name().is_some_and(|n| n == som_lang::PACKAGE_FILE)
}

/// The `@package.som` in `folder`, if there is one.
pub fn package_file(folder: &Path) -> Option<PathBuf> {
    Some(folder.join(som_lang::PACKAGE_FILE)).filter(|file| file.is_file())
}

/// What the `@package.som` at `file` says its package is: worked out while compiling, after
/// the standard library alone.
pub fn package(file: &Path, options: &Options) -> Result<Package, Failed> {
    let failed = |errors: Vec<Error>| Failed {
        errors,
        warnings: Vec::new(),
    };
    let folder = file.parent().unwrap_or(Path::new("."));
    let Some(library) = Session::std_only(folder, options) else {
        let (_, errors) = load::load_std(&options.toolchain);
        return Err(failed(errors.into_iter().map(Error::Load).collect()));
    };
    let (ast, errors) = load::load_package_on(&library.ast, file, &options.toolchain, &options.overlay);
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
        Some(som_mir::ConstKind::Str(text)) => Ok(read(&text)
            .unwrap_or_else(|| panic!("`Package::written` wrote what isn't read: {text:?}"))),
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
                    "extern.patches" => code.patches = given.into_iter().map(PathBuf::from).collect(),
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
/// program's folder, says. Empty if there's no `@package.som`.
pub(crate) fn dependencies(folder: &Path, root: &Path, options: &Options) -> Result<Vec<Found>, Vec<Error>> {
    let Some(file) = package_file(folder) else {
        return Ok(Vec::new());
    };
    let package = cached(&file, options)?;
    let mut found = Vec::new();
    let mut errors = Vec::new();
    // The C code it's built with is there for whatever reads the package: its headers are
    // imported, and what builds it finds the rest.
    for (url, message) in crate::extern_code::prepare(folder, &package, root) {
        errors.push(Error::Load(crate::LoadError::CodeFailed {
            file: file.clone(),
            url,
            message,
        }));
    }
    for used in &package.uses {
        let mut git = None;
        let place = match used {
            // Not a package: its code is compiled with this one.
            Dependency::Extern(_) => continue,
            Dependency::Local(path) => {
                let place = crate::load::tidy(&folder.join(path));
                match place.is_dir() {
                    true => Ok(place),
                    false => Err(format!("`local(\"{}\")`: there's no folder there", path.display())),
                }
            }
            Dependency::Git { url, at } => fetch(url, at, root).map(|(place, repo)| {
                git = Some((repo, at.clone()));
                place
            }),
        };
        let place = match place {
            Ok(place) => place,
            Err(message) => {
                errors.push(Error::Load(crate::LoadError::BadDependency { file: file.clone(), message }));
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
            None => place.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()),
        };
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


/// The packages the program at `path` uses, and its own, in the order they're built: each after
/// the ones it uses.
fn in_build_order(root: &Path, options: &Options) -> Result<Vec<(Found, Package)>, Vec<Error>> {
    fn visit(
        found: Found,
        root: &Path,
        options: &Options,
        seen: &mut Vec<PathBuf>,
        order: &mut Vec<(Found, Package)>,
    ) -> Result<(), Vec<Error>> {
        if seen.contains(&found.folder) {
            return Ok(());
        }
        seen.push(found.folder.clone());
        let Some(file) = package_file(&found.folder) else {
            return Ok(());
        };
        for used in dependencies(&found.folder, root, options)? {
            visit(used, root, options, seen, order)?;
        }
        let package = cached(&file, options)?;
        order.push((found, package));
        Ok(())
    }
    let program = Found {
        name: String::new(),
        folder: crate::load::tidy(root),
        git: None,
    };
    let mut order = Vec::new();
    visit(program, root, options, &mut Vec::new(), &mut order)?;
    Ok(order)
}

/// Runs what builds the C libraries of the program at `path` and the packages it uses, the
/// `build` of each `@package.som`, a package's after those of the ones it uses (the C code they're made of is
/// fetched already, by loading, and each library is compiled first). A git package's `build` is run only with `allow_git`, as
/// fetching one shouldn't be running its code: it's said as a warning instead. Nothing is run for
/// another system: its libraries aren't built here. It's the `extern` pass of the build, when
/// there's anything to run.
pub fn build_packages(path: &Path, options: &Options, allow_git: bool) -> Result<Vec<Warning>, Vec<Error>> {
    if options.toolchain.target.is_cross() {
        return Ok(Vec::new());
    }
    let root = load::program_folder(path);
    let order = in_build_order(&root, options)?;
    if order.iter().all(|(_, package)| package.build.is_empty() && !has_extern(package)) {
        return Ok(Vec::new());
    }
    run_steps(&order, allow_git, &options.toolchain)
}

/// Whether `package` is built with C code of a git repository.
fn has_extern(package: &Package) -> bool {
    package.uses.iter().any(|used| matches!(used, Dependency::Extern(_)))
}

/// Runs the `build` of each package in `order`.
fn run_steps(order: &[(Found, Package)], allow_git: bool, toolchain: &crate::Toolchain) -> Result<Vec<Warning>, Vec<Error>> {
    let mut skipped = Vec::new();
    for (found, package) in order {
        if let Err(failure) = crate::extern_code::compile(&found.folder, package, toolchain) {
            return Err(vec![Error::Load(crate::LoadError::BuildFailed {
                file: found.folder.join(som_lang::PACKAGE_FILE),
                command: failure.command,
                status: failure.status,
                output: failure.output,
            })]);
        }
        for step in &package.build {
            let shown = shown(step);
            if found.git.is_some() && !allow_git {
                skipped.push(Warning::BuildSkipped {
                    package: package.name.clone(),
                    command: shown,
                });
                continue;
            }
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
                command: shown,
                status,
                output: text,
            })]);
        }
    }
    Ok(skipped)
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
pub(crate) fn patched(place: &Path, folder: &Path, patches: &[PathBuf], group: &str) -> Result<PathBuf, String> {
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
        let text = std::fs::read(&file).map_err(|e| format!("can't read the patch `{}`: {e}", patch.display()))?;
        mix(&text);
        files.push(file);
    }
    let done = git_cache().join("patched").join(format!("{key:016x}"));
    if done.is_dir() {
        return Ok(done);
    }
    let partial = done.with_extension("partial");
    let _ = std::fs::remove_dir_all(&partial);
    let made = crate::timings::time_in(Some(group), "patch", || {
        let made = copy_tree(place, &partial).map_err(|e| format!("can't copy `{}`: {e}", place.display()));
        made.and_then(|()| {
            for (file, patch) in files.iter().zip(patches) {
                let shown = file.to_string_lossy();
                git(&["apply", "--whitespace=nowarn", &shown], Some(&partial))
                    .map_err(|e| format!("the patch `{}` doesn't apply: {e}", patch.display()))?;
            }
            Ok(())
        })
    });
    if let Err(e) = made {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(e);
    }
    match std::fs::rename(&partial, &done) {
        // Made at the same time by another som.
        Err(_) if done.is_dir() => {
            let _ = std::fs::remove_dir_all(&partial);
            Ok(done)
        }
        moved => moved.map(|()| done).map_err(|e| e.to_string()),
    }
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

#[cfg(not(unix))]
pub(crate) fn link_to(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other("a link, which this system doesn't give yet"))
}

/// `step` as it's typed: `make -C libs/cui`.
fn shown(step: &BuildStep) -> String {
    let mut words = vec![step.program.clone()];
    words.extend(step.args.iter().map(|a| match a.is_empty() || a.contains(' ') {
        true => format!("{a:?}"),
        false => a.clone(),
    }));
    words.join(" ")
}

/// The name the `@package.som` in `folder` gives its package, if it has one that says.
pub(crate) fn name(folder: &Path, options: &Options) -> Option<String> {
    cached(&package_file(folder)?, options).ok().map(|package| package.name)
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
    (file, text, format!("{:?}", options.toolchain.target)).hash(&mut h);
    let key = h.finish();
    if let Some(package) = CACHE.lock().ok().and_then(|c| c.as_ref()?.get(&key).cloned()) {
        return Ok(package);
    }
    let package = package(file, options).map_err(|failed| failed.errors)?;
    if let Ok(mut cache) = CACHE.lock() {
        cache.get_or_insert_with(HashMap::new).insert(key, package.clone());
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
pub(crate) fn fetch_in(url: &str, at: &str, root: &Path, group: Option<&str>) -> Result<(PathBuf, String), String> {
    let bare = url.split_once("://").map_or(url, |(_, rest)| rest).trim_end_matches('/');
    let parts: Vec<&str> = bare.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 3 || at.is_empty() {
        return Err(format!(
            "`git(\"{url}\", \"{at}\")`: say the repository as `host/owner/repo`, and a tag, branch or commit"
        ));
    }
    let (repo, inside) = parts.split_at(3);
    let remote = format!("https://{}", repo.join("/"));
    let repo = repo.join("/");
    let commit = match locked(root, &repo, at) {
        Some(commit) => commit,
        // A commit, written whole, is always the same one.
        None if is_commit(at) => at.to_ascii_lowercase(),
        None => {
            let commit = timed(group, || commit_of(&remote, at))
                .map_err(|e| format!("`git(\"{url}\", \"{at}\")`: {e}"))?;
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
        false => Err(format!("`git(\"{url}\", \"{at}\")`: there's no folder `{}` in it", inside.join("/"))),
    }
}

/// Where `commit` of `repo` is fetched to.
fn checkout_of(repo: &str, commit: &str) -> PathBuf {
    let clean = |s: &str| s.replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '.', "_");
    git_cache().join(repo.split('/').map(clean).collect::<Vec<_>>().join("/")).join(commit)
}

/// Where fetched repositories are kept: `$SOM_CACHE/git`, or `~/.cache/som/git`.
fn git_cache() -> PathBuf {
    match std::env::var_os("SOM_CACHE") {
        Some(cache) => PathBuf::from(cache).join("git"),
        None => {
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
            PathBuf::from(home.unwrap_or_default()).join(".cache").join("som").join("git")
        }
    }
}

/// Runs git with `args`, in `dir` if there's one: what it printed, or why it couldn't.
fn git(args: &[&str], dir: Option<&Path>) -> Result<String, String> {
    let mut command = std::process::Command::new("git");
    command.args(args);
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let out = command.output().map_err(|e| format!("can't run git: {e}"))?;
    match out.status.success() {
        true => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
        false => Err(String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("git failed").to_string()),
    }
}

/// The commit tag, branch or commit `at` of `remote` is now, asking it: a tag before a branch
/// of the same name. A commit is written whole, as only a tag or branch can be asked for.
fn commit_of(remote: &str, at: &str) -> Result<String, String> {
    let refs = git(&["ls-remote", remote, at], None).map_err(|e| format!("can't reach {remote}: {e}"))?;
    let named = |name: &str| {
        (refs.lines())
            .filter_map(|line| line.split_once('\t'))
            .find(|(_, r)| *r == name)
            .map(|(commit, _)| commit.to_string())
    };
    let tag = format!("refs/tags/{at}");
    let found = named(&format!("{tag}^{{}}")).or_else(|| named(&tag)).or_else(|| named(&format!("refs/heads/{at}")));
    match found {
        Some(commit) => Ok(commit),
        None if at.chars().all(|c| c.is_ascii_hexdigit()) => Err(format!("there's no tag or branch `{at}`: a commit is written whole, all 40 characters")),
        None => Err(format!("there's no tag or branch `{at}`")),
    }
}

/// Whether `at` is a commit, written whole.
fn is_commit(at: &str) -> bool {
    at.len() == 40 && at.chars().all(|c| c.is_ascii_hexdigit())
}

/// Clones `commit` of `remote` into `into`: only that commit, or the whole history if
/// `remote` won't give it alone. Into a folder beside it first, so a clone that fails leaves
/// nothing behind.
fn clone(remote: &str, commit: &str, into: &Path) -> Result<(), String> {
    let partial = into.with_extension("partial");
    let _ = std::fs::remove_dir_all(&partial);
    std::fs::create_dir_all(&partial).map_err(|e| e.to_string())?;
    let target = partial.to_string_lossy().into_owned();
    let alone = git(&["init", "--quiet", &target], None)
        .and_then(|_| git(&["fetch", "--quiet", "--depth", "1", remote, commit], Some(&partial)))
        .and_then(|_| git(&["checkout", "--quiet", "FETCH_HEAD"], Some(&partial)));
    if alone.is_err() {
        let _ = std::fs::remove_dir_all(&partial);
        let whole = git(&["clone", "--quiet", remote, &target], None)
            .and_then(|_| git(&["checkout", "--quiet", commit], Some(&partial)));
        if let Err(e) = whole {
            let _ = std::fs::remove_dir_all(&partial);
            return Err(format!("can't fetch {remote} at {commit}: {e}"));
        }
    }
    match std::fs::rename(&partial, into) {
        // Fetched at the same time by another som.
        Err(_) if into.is_dir() => {
            let _ = std::fs::remove_dir_all(&partial);
            Ok(())
        }
        done => done.map_err(|e| e.to_string()),
    }
}

/// A git repository's commit, as `@package.lock` says it.
#[derive(Debug, Clone, PartialEq)]
pub struct Locked {
    /// `host/owner/repo`.
    pub repo: String,
    /// The tag or branch the packages from it are used at, or the commit.
    pub at: String,
    pub commit: String,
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
            })
        })
        .collect()
}

/// `locked` as `@package.lock` is written: a line for each repository and tag or branch, in
/// order, after one saying what it is.
fn written_lock(locked: &[Locked]) -> String {
    let mut text = String::from("# the commit each git package is fetched at: `som package update` fetches them anew\n");
    for l in locked {
        text.push_str(&format!("{} {} {}\n", escaped(&l.repo), escaped(&l.at), escaped(&l.commit)));
    }
    text
}

/// Writes `locked` as the `@package.lock` in `root`.
pub(crate) fn write_lock(root: &Path, locked: &[Locked]) -> Result<(), String> {
    let file = root.join(som_lang::LOCK_FILE);
    std::fs::write(&file, written_lock(locked)).map_err(|e| format!("can't write `{}`: {e}", file.display()))
}

/// The commit the `@package.lock` in `root` says `repo` is at for `at`.
fn locked(root: &Path, repo: &str, at: &str) -> Option<String> {
    (read_lock(root).into_iter())
        .find(|l| l.repo == repo && l.at == at)
        .map(|l| l.commit)
}

/// Says in the `@package.lock` in `root` that `repo` is at `commit` for `at`.
fn lock(root: &Path, repo: &str, at: &str, commit: &str) -> Result<(), String> {
    static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _writing = WRITING.lock();
    let mut locked = read_lock(root);
    if locked.iter().any(|l| l.repo == repo && l.at == at) {
        return Ok(());
    }
    locked.push(Locked {
        repo: repo.to_string(),
        at: at.to_string(),
        commit: commit.to_string(),
    });
    locked.sort_by(|a, b| (&a.repo, &a.at).cmp(&(&b.repo, &b.at)));
    write_lock(root, &locked)
}

/// `a b` as `a\sb`: what [`unescaped`] reads back.
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\").replace('\n', "\\n").replace(' ', "\\s")
}

/// A repository whose commit `som package update` changed: `from` none if it's new, `to` none if
/// nothing uses it any more.
#[derive(Debug, Clone, PartialEq)]
pub struct Updated {
    pub repo: String,
    pub at: String,
    pub from: Option<String>,
    pub to: Option<String>,
}

/// Fetches the git packages the program at `path` uses, and the C code they're built with, anew: each at the commit its tag or
/// branch is at now, said in its `@package.lock`. With `names`, only those packages (and
/// any other from the same repository and tag or branch); without, every one, and the lock
/// then says nothing of the ones nothing uses. If one can't be fetched, the lock is left as
/// it was.
pub fn update(path: &Path, toolchain: &crate::Toolchain, names: &[String]) -> Result<Vec<Updated>, Vec<Error>> {
    let root = load::program_folder(path);
    let before = read_lock(&root);
    let kept = match names.is_empty() {
        true => Vec::new(),
        false => {
            let asked = updated_by_name(&root, toolchain, names)?;
            (before.iter())
                .filter(|l| !asked.iter().any(|(repo, at)| *repo == l.repo && *at == l.at))
                .cloned()
                .collect()
        }
    };
    let _ = std::fs::remove_file(root.join(som_lang::LOCK_FILE));
    if !kept.is_empty() {
        write_lock(&root, &kept).map_err(|message| vec![bad(&root, message)])?;
    }
    let (_, errors) = load::load(path, toolchain);
    let failed: Vec<Error> = (errors.into_iter())
        .filter(|e| matches!(e, crate::LoadError::BadDependency { .. } | crate::LoadError::CodeFailed { .. } | crate::LoadError::Package(_)))
        .map(Error::Load)
        .collect();
    if !failed.is_empty() {
        if !before.is_empty() {
            let _ = write_lock(&root, &before);
        }
        return Err(failed);
    }
    let after = read_lock(&root);
    let commit = |locks: &[Locked], l: &Locked| {
        (locks.iter())
            .find(|o| o.repo == l.repo && o.at == l.at)
            .map(|o| o.commit.clone())
    };
    let changed = (after.iter())
        .map(|l| (l, commit(&before, l), Some(l.commit.clone())))
        .chain(before.iter().filter(|l| commit(&after, l).is_none()).map(|l| (l, Some(l.commit.clone()), None)))
        .filter(|(_, from, to)| from != to)
        .map(|(l, from, to)| Updated {
            repo: l.repo.clone(),
            at: l.at.clone(),
            from,
            to,
        });
    Ok(changed.collect())
}

/// `host/owner/repo` of a git `url`, which may go on to a folder in it.
fn repo_of(url: &str) -> Option<String> {
    let bare = url.split_once("://").map_or(url, |(_, rest)| rest).trim_end_matches('/');
    let parts: Vec<&str> = bare.split('/').filter(|p| !p.is_empty()).collect();
    Some(parts.get(..3)?.join("/"))
}

/// What C code is called when it says nothing: the last part of its `url`, `stb`.
fn repo_name(url: &str) -> String {
    url.trim_end_matches('/').rsplit('/').next().unwrap_or_default().to_string()
}

/// The repositories and tags or branches the packages `names` are from: each one the
/// program in `root` uses, or its packages do.
fn updated_by_name(root: &Path, toolchain: &crate::Toolchain, names: &[String]) -> Result<Vec<(String, String)>, Vec<Error>> {
    let options = Options {
        toolchain: toolchain.clone(),
        ..Default::default()
    };
    let mut used: Vec<Found> = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for found in dependencies(&folder, root, &options)? {
            if !used.iter().any(|u| u.folder == found.folder) {
                folders.push(found.folder.clone());
                used.push(found);
            }
        }
        // The C code a package is built with is asked for by its library's name, `stb`: with no
        // folder, as it isn't a package a program could find.
        if let Some(file) = package_file(&folder) {
            for used_code in cached(&file, &options)?.uses {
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
                format!("`{name}` is a local package: it's used as its folder is, and there's nothing to fetch")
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
    })
}

/// Where a git package the program in `root` uses is: the commit its `@package.lock` says
/// (or `at`, a commit written whole), and whether that's been fetched. None if it says
/// none, or `url` isn't a repository.
pub fn pinned(url: &str, at: &str, root: &Path) -> Option<(String, bool)> {
    let repo = repo_of(url)?;
    let commit = locked(root, &repo, at).or_else(|| is_commit(at).then(|| at.to_ascii_lowercase()))?;
    let fetched = checkout_of(&repo, &commit).is_dir();
    Some((commit, fetched))
}

/// The C libraries the `@package.som` in `folder` says its package is built with, by the name `use`
/// calls each, and the header it imports, if it says: for `use jolt`.
pub(crate) fn externs(folder: &Path, options: &Options) -> Vec<(String, Option<String>)> {
    let Some(file) = package_file(folder) else {
        return Vec::new();
    };
    let Ok(package) = cached(&file, options) else {
        return Vec::new();
    };
    let mut found: Vec<(String, Option<String>)> = Vec::new();
    for used in &package.uses {
        let Dependency::Extern(code) = used else {
            continue;
        };
        let header = Some(code.header.clone()).filter(|h| !h.is_empty());
        match found.iter_mut().find(|(name, _)| *name == code.name) {
            // One library of several repositories: the header any of them says.
            Some((_, said)) => {
                if said.is_none() {
                    *said = header;
                }
            }
            None => found.push((code.name.clone(), header)),
        }
    }
    found
}
