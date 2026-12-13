//! `@package.som`: what a package is, worked out while compiling. The file is checked after
//! the standard library alone, `@package text` is run, and what `Package`'s `written` prop
//! wrote is read back here.

use std::path::{Path, PathBuf};

use crate::{Error, Failed, Library, Options, check_loaded_on, load};

/// What a package's `@package.som` says it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub name: String,
    pub about: String,
    pub license: String,
    pub uses: Vec<Dependency>,
}

/// Where a package it uses is found.
#[derive(Debug, Clone, PartialEq)]
pub enum Dependency {
    /// A folder of this computer, as written: relative to the `@package.som`.
    Local(PathBuf),
    /// A git repository, at a tag, branch or commit.
    Git { url: String, at: String },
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
    let Some(library) = Library::std_only(folder, options) else {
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

/// The packages the `@package.som` in `folder` says it uses, each by its name and folder: a
/// `local` one where it says, a `git` one where it's fetched to. Empty if there's no
/// `@package.som`. A package's name is the one its own `@package.som` gives, or its folder's.
pub(crate) fn dependencies(
    folder: &Path,
    options: &Options,
) -> Result<Vec<(String, PathBuf)>, Vec<Error>> {
    let Some(file) = package_file(folder) else {
        return Ok(Vec::new());
    };
    let package = cached(&file, options)?;
    let mut found = Vec::new();
    let mut errors = Vec::new();
    for used in &package.uses {
        let place = match used {
            Dependency::Local(path) => {
                let place = crate::load::tidy(&folder.join(path));
                match place.is_dir() {
                    true => Ok(place),
                    false => Err(format!("`local(\"{}\")`: there's no folder there", path.display())),
                }
            }
            Dependency::Git { url, at } => fetch(url, at),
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
        found.push((name, place));
    }
    match errors.is_empty() {
        true => Ok(found),
        false => Err(errors),
    }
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

/// Where the git repository `url` is, at the tag, branch or commit `at`: cloned into the
/// cache the first time, and used as it is after. `url` is `host/owner/repo`, then the folder
/// in it, if the package is one of several there: `github.com/Somfic/som-libs/json`.
fn fetch(url: &str, at: &str) -> Result<PathBuf, String> {
    let bare = url.split_once("://").map_or(url, |(_, rest)| rest).trim_end_matches('/');
    let parts: Vec<&str> = bare.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 3 || at.is_empty() {
        return Err(format!(
            "`git(\"{url}\", \"{at}\")`: say the repository as `host/owner/repo`, and a tag, branch or commit"
        ));
    }
    let (repo, inside) = parts.split_at(3);
    let clean = |s: &str| s.replace(|c: char| !c.is_alphanumeric() && c != '-' && c != '.', "_");
    let checkout = git_cache().join(repo.iter().map(|p| clean(p)).collect::<Vec<_>>().join("/")).join(clean(at));
    if !checkout.is_dir() {
        clone(&format!("https://{}", repo.join("/")), at, &checkout)?;
    }
    let place = inside.iter().fold(checkout, |p, s| p.join(s));
    match place.is_dir() {
        true => Ok(place),
        false => Err(format!("`git(\"{url}\", \"{at}\")`: there's no folder `{}` in it", inside.join("/"))),
    }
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

/// Clones `repo` at `at` into `into`: a tag or branch at once, a commit by checking it out
/// after. Into a folder beside it first, so a clone that fails leaves nothing behind.
fn clone(repo: &str, at: &str, into: &Path) -> Result<(), String> {
    use std::process::Command;
    let partial = into.with_extension("partial");
    let _ = std::fs::remove_dir_all(&partial);
    std::fs::create_dir_all(partial.parent().unwrap_or(into)).map_err(|e| e.to_string())?;
    let git = |args: &[&str], dir: Option<&Path>| {
        let mut command = Command::new("git");
        command.args(args);
        if let Some(dir) = dir {
            command.current_dir(dir);
        }
        command.output()
    };
    let target = partial.to_string_lossy().into_owned();
    let branch = git(&["clone", "--quiet", "--depth", "1", "--branch", at, repo, &target], None);
    let cloned = match branch {
        Ok(out) if out.status.success() => true,
        Err(e) => return Err(format!("can't run git to fetch {repo}: {e}")),
        Ok(_) => {
            // Not a tag or branch: a commit, in the whole history.
            let _ = std::fs::remove_dir_all(&partial);
            let whole = git(&["clone", "--quiet", repo, &target], None);
            let checked = whole.is_ok_and(|o| o.status.success())
                && git(&["checkout", "--quiet", at], Some(&partial)).is_ok_and(|o| o.status.success());
            checked
        }
    };
    if !cloned {
        let _ = std::fs::remove_dir_all(&partial);
        return Err(format!("can't fetch {repo} at `{at}`: no such repository, tag, branch or commit"));
    }
    std::fs::rename(&partial, into).map_err(|e| e.to_string())
}
