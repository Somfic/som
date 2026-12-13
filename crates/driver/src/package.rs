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
