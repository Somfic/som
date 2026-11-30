//! Each `use a::b;` loads module `a::b`: the standard library's module of that name if
//! there is one, otherwise the `.som` files in `<folder of the using module>/a/b/`. Modules
//! are identified by name, so every `use b;` in a program refers to the same module.

use som_ast::{Ast, Item, Span};
use som_base::message as m;
use som_base::{Diagnostic, Label, Source, msg};
use som_parser::{ParseError, parse_file};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::toolchain::{self, Toolchain};
use crate::{stdlib, targets};

#[derive(Debug)]
pub enum LoadError {
    HeaderNotFound {
        header: String,
        span: Span,
        searched: Vec<PathBuf>,
    },
    /// The header exists, but clang couldn't read it.
    HeaderFailed {
        header: String,
        span: Span,
        message: String,
    },
    ModuleNotFound {
        name: String,
        path: PathBuf,
        span: Span,
        /// The modules next to where it was looked for, as they're written in a `use`.
        nearby: Vec<String>,
    },
    CircularDependency {
        name: String,
        span: Span,
    },
    NoStandardLibrary {
        searched: Vec<PathBuf>,
        span: Span,
    },
    Io {
        path: PathBuf,
        message: String,
    },
    Parse(ParseError),
}

impl LoadError {
    pub fn to_diagnostic(&self) -> Diagnostic {
        match self {
            LoadError::ModuleNotFound {
                name,
                path,
                span,
                nearby,
            } => {
                let mut d =
                    Diagnostic::error(msg!["module ", m::module(name), " not found"]).with_label(
                        Label::primary(span.clone(), msg!["looked in ", m::path(path.display())]),
                    );
                // By the last part of the path: `som::ioo` is close to `som::io`, `som::vec`
                // isn't to `som::mem`.
                let last = |n: &str| n.rsplit("::").next().unwrap_or(n).to_string();
                let lasts: Vec<String> = nearby.iter().map(|n| last(n)).collect();
                let close = som_base::diagnostics::closest_match(&last(name), &lasts, 2)
                    .and_then(|l| nearby.iter().find(|n| last(n) == l));
                if let Some(close) = close {
                    d = d
                        .with_hint(msg!["did you mean ", m::module(close), "?"])
                        .with_fix(som_base::Fix::replace(
                            msg!["change to ", m::code(close)],
                            span.clone(),
                            close.to_string(),
                        ));
                } else if !nearby.is_empty() {
                    let mut hint = msg!["modules there: "];
                    for (i, module) in nearby.iter().enumerate() {
                        if i > 0 {
                            hint.push(", ");
                        }
                        hint.push(m::module(module));
                    }
                    d = d.with_hint(hint);
                }
                // What people look for in the standard library is at its root, for everyone.
                if stdlib::is_std_module(name) {
                    d = d.with_hint(msg![
                        m::code("List"),
                        ", ",
                        m::code("Map"),
                        ", ",
                        m::code("string"),
                        ", ",
                        m::code("Rc"),
                        " and the rest of ",
                        m::module(som_lang::PRELUDE_MODULE),
                        " itself need no ",
                        m::code("use")
                    ]);
                }
                d
            }
            LoadError::NoStandardLibrary { searched, span } => {
                let searched: Vec<String> =
                    searched.iter().map(|p| p.display().to_string()).collect();
                Diagnostic::error("cannot find the standard library")
                    .with_label(Label::primary(span.clone(), "needed here"))
                    .with_hint(msg![
                        "looked in ",
                        searched.join(", "),
                        "; set ",
                        m::code("SOM_STD"),
                        " to its folder"
                    ])
            }
            LoadError::CircularDependency { name, span } => {
                Diagnostic::error(msg!["module ", m::module(name), " uses itself"])
                    .with_label(Label::primary(span.clone(), "this completes a cycle"))
            }
            LoadError::Io { path, message } => Diagnostic::error(msg![
                "could not read ",
                m::path(path.display()),
                format!(": {message}")
            ]),
            LoadError::Parse(error) => error.to_diagnostic(),
            LoadError::HeaderNotFound {
                header,
                span,
                searched,
            } => {
                let mut looked = msg!["looked in "];
                for (i, dir) in searched.iter().enumerate() {
                    looked.push(if i == 0 { "" } else { ", " });
                    looked.push(m::path(dir.display()));
                }
                Diagnostic::error(msg!["cannot find header ", m::path(header)])
                    .with_label(Label::primary(span.clone(), "not found"))
                    .with_hint(looked)
            }
            LoadError::HeaderFailed {
                header,
                span,
                message,
            } => Diagnostic::error(msg!["cannot import ", m::path(header)])
                .with_label(Label::primary(span.clone(), message.clone())),
        }
    }
}

/// Loads the program at `path` (a file or a directory) and everything it uses.
pub fn load(path: &Path, toolchain: &Toolchain) -> (Ast, Vec<LoadError>) {
    crate::timings::time("load", || load_with(path, toolchain, &HashMap::new(), None))
}

/// Like [`load`], reading files in `overlay` from there instead of from disk: an
/// editor's unsaved changes. With `opened`, a file in one of the program's folders, its
/// module is loaded too, whether anything uses it or not.
pub fn load_with(
    path: &Path,
    toolchain: &Toolchain,
    overlay: &HashMap<PathBuf, String>,
    opened: Option<&Path>,
) -> (Ast, Vec<LoadError>) {
    // `.build/imports/raylib.som` is generated for the program around the build folder, so
    // it's that program that gets loaded, not one of its own in `imports/`.
    let program = generated_for(path);
    let path = program.as_deref().unwrap_or(path);

    let mut loader = Loader::new(toolchain, overlay);
    // A file in the standard library is checked as part of it: the program is the standard
    // library itself, loaded once, as `som`, around an empty program in its folder (where
    // imported headers are cached, in `.build/imports/`).
    let in_std = stdlib::contains(path).then(stdlib::root).flatten();
    loader.root = in_std.map_or_else(|| folder_of(path), Path::to_path_buf);
    loader.load_std();
    // The program is a unit of its own, after the standard library's.
    if in_std.is_none() {
        loader.ast.start_unit();
    }
    loader.load_program(path, opened, in_std.is_some());
    (loader.ast, loader.errors)
}

/// The standard library on its own, for `toolchain`'s system: what a program is loaded
/// after, by [`load_on`], the same in every program.
pub fn load_std(toolchain: &Toolchain) -> (Ast, Vec<LoadError>) {
    let mut loader = Loader::new(toolchain, &HashMap::new());
    loader.root = stdlib::root().map_or_else(PathBuf::new, Path::to_path_buf);
    loader.load_std();
    (loader.ast, loader.errors)
}

/// The program at `path` loaded after `std`, which [`load_std`] loaded for the same system:
/// as [`load`] would, without loading the standard library again.
pub fn load_on(std: &Ast, path: &Path, toolchain: &Toolchain) -> (Ast, Vec<LoadError>) {
    load_on_with(std, path, toolchain, &HashMap::new(), None)
}

/// [`load_on`], as [`load_with`] is to [`load`].
pub fn load_on_with(
    std: &Ast,
    path: &Path,
    toolchain: &Toolchain,
    overlay: &HashMap<PathBuf, String>,
    opened: Option<&Path>,
) -> (Ast, Vec<LoadError>) {
    let program = generated_for(path);
    let path = program.as_deref().unwrap_or(path);
    let mut loader = Loader::after(std, toolchain, overlay);
    loader.root = folder_of(path);
    loader.load_program(path, opened, false);
    (loader.ast, loader.errors)
}

/// The libraries the program at `path` uses, which aren't the program's own modules: each by
/// its name and folder (`wgpu`, `libs/wgpu`), in the order they're first used. What else is
/// wrong with it is found when it's loaded.
pub fn libraries_used(
    path: &Path,
    toolchain: &Toolchain,
    overlay: &HashMap<PathBuf, String>,
) -> Vec<(String, PathBuf)> {
    let program = generated_for(path);
    let path = program.as_deref().unwrap_or(path);
    let mut loader = Loader::new(toolchain, overlay);
    loader.root = folder_of(path);
    loader.libraries = Some(Vec::new());
    let root = loader.ast.add_module("", loader.root.clone());
    match path.is_dir() {
        true => loader.load_dir(root, path),
        false => loader.load_file(root, path),
    }
    loader.import_headers(root);
    loader.load_uses(root);
    loader.libraries.unwrap_or_default()
}

/// The libraries library `folder` uses, as [`libraries_used`] gives a program's.
pub fn library_uses(
    name: &str,
    folder: &Path,
    root: &Path,
    toolchain: &Toolchain,
) -> Vec<(String, PathBuf)> {
    let mut loader = Loader::new(toolchain, &HashMap::new());
    loader.root = root.to_path_buf();
    loader.libraries = Some(Vec::new());
    loader.load_module(name.to_string(), folder, nowhere(), name);
    let mut used = loader.libraries.unwrap_or_default();
    used.retain(|(n, _)| n != name);
    used
}

/// Library `name`, in `folder`, loaded after `base`: the standard library and the libraries
/// it uses, loaded and checked for the same system. Headers are imported for the program in
/// `root`, which it's loaded for.
pub fn load_library_on(
    base: &Ast,
    name: &str,
    folder: &Path,
    root: &Path,
    toolchain: &Toolchain,
) -> (Ast, Vec<LoadError>) {
    let mut loader = Loader::after(base, toolchain, &HashMap::new());
    loader.root = root.to_path_buf();
    loader.load_module(name.to_string(), folder, nowhere(), name);
    loader.expand(true);
    (loader.ast, loader.errors)
}

impl Loader {
    fn new(toolchain: &Toolchain, overlay: &HashMap<PathBuf, String>) -> Loader {
        let mut loader = Loader {
            toolchain: toolchain.clone(),
            overlay: overlay.clone(),
            ..Loader::default()
        };
        loader.ast.system = Some(targets::system_condition(toolchain.target.os()));
        loader
    }

    /// One that goes on after `base`, the units checked before: its modules are loaded, and
    /// so are the headers imported into them.
    fn after(base: &Ast, toolchain: &Toolchain, overlay: &HashMap<PathBuf, String>) -> Loader {
        let mut loader = Loader::new(toolchain, overlay);
        loader.ast = base.clone();
        loader.ast.start_unit();
        loader.ast.precompiled = loader.ast.unit;
        loader.loaded = base.modules.iter().map(|m| m.name.to_string()).collect();
        loader.imported = loader.loaded.clone();
        loader
    }

    /// The standard library first, so it's the same nodes, numbered the same, in every
    /// program: it's always there by its full name, `som::io::printf`, without a `use`;
    /// `use som::io;` is for naming what's in it unqualified. Its `@for`s are written out
    /// before the program is loaded: unit 0, before the program's.
    fn load_std(&mut self) {
        let root_folder = self.root.clone();
        let std = som_ast::STD_UNIT;
        self.load_module(som_lang::PRELUDE_MODULE.into(), &root_folder, nowhere(), std);
        let errors = som_parser::expand_reflected(&mut self.ast);
        self.errors.extend(errors.into_iter().map(LoadError::Parse));
        targets::decide(&mut self.ast, self.toolchain.target.os());
    }

    /// The program at `path`, in the unit started for it after the standard library; or with
    /// `in_std`, an empty one in its folder, as the standard library is the program.
    fn load_program(&mut self, path: &Path, opened: Option<&Path>, in_std: bool) {
        let root = self.ast.add_module("", self.root.clone());
        if in_std {
            self.ast.modules[root].unit = som_ast::STD_UNIT.into();
        } else {
            if path.is_dir() {
                self.load_dir(root, path);
            } else {
                self.load_file(root, path);
            }
            self.import_headers(root);
            self.load_uses(root);
            // The open file's module, named after its folder within the program: `help`.
            if let Some(file) = opened
                && let Some(folder) = file.parent()
                && let Ok(within) = folder.strip_prefix(folder_of(path))
                && !within.as_os_str().is_empty()
            {
                let name: Vec<String> = (within.components())
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect();
                let unit = self.ast.modules[root].unit.clone();
                self.load_module(name.join("::"), folder, nowhere(), &unit);
            }
        }
        self.expand(!in_std);
    }

    /// With `new_unit`, the earlier units' `@for` over a generic `T`, for this unit's structs
    /// too; then this unit's own `@for v in Kind { … }`, now that every module, and `Kind`,
    /// is loaded.
    fn expand(&mut self, new_unit: bool) {
        if new_unit {
            let errors = som_parser::expand_for_new_structs(&mut self.ast);
            self.errors.extend(errors.into_iter().map(LoadError::Parse));
        }
        let errors = som_parser::expand_reflected(&mut self.ast);
        self.errors.extend(errors.into_iter().map(LoadError::Parse));
        targets::decide(&mut self.ast, self.toolchain.target.os());
    }
}

/// The program a `.build/imports/` folder (`.build/<triple>/imports/` for another system), or
/// a file in one, was generated for: the folder around `.build/`.
fn generated_for(path: &Path) -> Option<PathBuf> {
    let folder = std::path::absolute(folder_of(path)).ok()?;
    if folder.file_name()? != toolchain::IMPORTS_DIR {
        return None;
    }
    let build = (folder.ancestors().skip(1).take(2)).find(|dir| {
        dir.file_name()
            .is_some_and(|name| name == toolchain::BUILD_DIR)
    })?;
    build.parent().map(Path::to_path_buf)
}

/// The folder of the program at `path`, as loading it takes it: where its headers are
/// imported, and what it builds goes.
pub(crate) fn program_folder(path: &Path) -> PathBuf {
    let program = generated_for(path);
    folder_of(program.as_deref().unwrap_or(path))
}

/// Where a module no `use` asked for is used from.
fn nowhere() -> Span {
    Span::empty(Arc::new(Source::from_raw("")))
}

fn folder_of(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().map(Path::to_path_buf).unwrap_or_default()
    }
}

#[derive(Default)]
struct Loader {
    ast: Ast,
    errors: Vec<LoadError>,
    loaded: HashSet<String>,
    loading: HashSet<String>,
    toolchain: Toolchain,
    /// Library modules whose header has been imported.
    imported: HashSet<String>,
    overlay: HashMap<PathBuf, String>,
    /// The program's folder, where imported headers are cached.
    root: PathBuf,
    /// Only finding which libraries are used ([`libraries_used`]): they're put here instead of
    /// loaded, and the standard library isn't loaded at all.
    libraries: Option<Vec<(String, PathBuf)>>,
}

impl Loader {
    fn load_dir(&mut self, module: som_ast::ModuleId, folder: &Path) {
        let mut files: Vec<PathBuf> = match std::fs::read_dir(folder) {
            Ok(entries) => entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| is_source(p))
                .collect(),
            Err(err) => {
                self.errors.push(LoadError::Io {
                    path: folder.to_path_buf(),
                    message: err.to_string(),
                });
                return;
            }
        };
        files.sort();
        for file in files {
            self.load_file(module, &file);
        }
    }

    fn load_file(&mut self, module: som_ast::ModuleId, file: &Path) {
        if let Some(text) = self.overlay.get(file) {
            let source = Source::from_raw_at(text.as_str(), file);
            return self.parse(module, source);
        }
        match Source::from_file(file) {
            Ok(source) => self.parse(module, source),
            Err(err) => self.errors.push(LoadError::Io {
                path: file.to_path_buf(),
                message: err.to_string(),
            }),
        }
    }

    fn parse(&mut self, module: som_ast::ModuleId, source: Source) {
        let errors = parse_file(Arc::new(source), &mut self.ast, module);
        self.errors.extend(errors.into_iter().map(LoadError::Parse));
    }

    fn load_uses(&mut self, module: som_ast::ModuleId) {
        let folder = self.ast.modules[module].path.clone();
        let uses: Vec<(String, PathBuf, Span)> = self.ast.modules[module]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Use(u) => {
                    let path = u
                        .path
                        .segments
                        .iter()
                        .fold(folder.clone(), |p, s| p.join(&*s.name));
                    Some((u.path.to_string(), path, u.path.span()))
                }
                _ => None,
            })
            .chain(self.ast.modules[module].block_uses.iter().map(|path| {
                let folder = path
                    .segments
                    .iter()
                    .fold(folder.clone(), |p, s| p.join(&*s.name));
                (path.to_string(), folder, path.span())
            }))
            .collect();

        let unit = self.ast.modules[module].unit.clone();
        for (name, path, span) in uses {
            self.load_module(name, &path, span, &unit);
        }
    }

    /// Imports the C headers `module` names, before its `use`s are followed, so `use raylib;`
    /// finds the imported module.
    fn import_headers(&mut self, module: som_ast::ModuleId) {
        let (ast, toolchain, imported, errors) = (
            &mut self.ast,
            &self.toolchain,
            &mut self.imported,
            &mut self.errors,
        );
        let root = &self.root;
        for name in crate::headers::import(ast, module, root, toolchain, imported, errors) {
            self.loaded.insert(name);
        }
    }

    /// `unit` is the one of the module whose `use` it is: a module of its own folder is part
    /// of it.
    fn load_module(&mut self, name: String, folder: &Path, span: Span, unit: &str) {
        if self.loaded.contains(&name) {
            return;
        }
        if let Some(libraries) = &mut self.libraries
            && (stdlib::is_std_module(&name) || !folder.is_dir())
        {
            let library = name.split("::").next().unwrap_or(&name);
            if !stdlib::is_std_module(&name)
                && !libraries.iter().any(|(l, _)| l == library)
                && let Some(folder) = stdlib::library_folder(library)
            {
                libraries.push((library.to_string(), folder));
            }
            return;
        }
        if self.loading.contains(&name) {
            // The standard library's modules use each other; names resolve whatever the order.
            if stdlib::is_std_module(&name) {
                return;
            }
            self.errors
                .push(LoadError::CircularDependency { name, span });
            return;
        }

        let module = if let Some(folder) = stdlib::folder(&name) {
            let module = self.ast.add_module(name.as_str(), folder.clone());
            self.ast.modules[module].unit = som_ast::STD_UNIT.into();
            // `som::OS`, the system it's compiled for, written for each build.
            if name == som_lang::PRELUDE_MODULE {
                self.parse(module, targets::target_source(&self.toolchain.target));
            }
            // Every system's C library, the target's first.
            if name == som_lang::LIBC_MODULE {
                for source in targets::libc_sources(self.toolchain.target.os()) {
                    self.parse(module, source);
                }
            } else {
                self.load_dir(module, &folder);
            }
            module
        } else if stdlib::is_std_module(&name) && stdlib::root().is_none() {
            self.errors.push(LoadError::NoStandardLibrary {
                searched: stdlib::candidates(),
                span,
            });
            return;
        } else if folder.is_dir() {
            let module = self.ast.add_module(name.as_str(), folder.to_path_buf());
            self.ast.modules[module].unit = unit.into();
            self.load_dir(module, folder);
            module
        } else if let Some(library) = stdlib::library_folder(&name) {
            // Not one of the program's own: a library, `use wgpu;`.
            let module = self.ast.add_module(name.as_str(), library.clone());
            let library_name = name.split("::").next().unwrap_or(&name);
            self.ast.modules[module].unit = library_name.into();
            self.load_dir(module, &library);
            module
        } else {
            let nearby = nearby_modules(&name, folder);
            self.errors.push(LoadError::ModuleNotFound {
                name,
                path: folder.to_path_buf(),
                span,
                nearby,
            });
            return;
        };

        self.loading.insert(name.clone());
        self.import_headers(module);
        self.load_uses(module);
        self.loading.remove(&name);
        self.loaded.insert(name.clone());
        // A standard library module comes with the ones inside it: `use som;` gives
        // `som::data::String`.
        for child in stdlib::submodules(&name) {
            self.load_module(child, folder, span.clone(), unit);
        }
    }
}

/// The modules next to `name`, which was looked for in `folder`, as a `use` writes them: the
/// standard library's inside its parent (`som::io` beside `som::vec`), or the folders of
/// `.som` files beside `folder`.
fn nearby_modules(name: &str, folder: &Path) -> Vec<String> {
    let parent = name.rsplit_once("::").map(|(parent, _)| parent);
    if let Some(parent) = parent
        && stdlib::is_std_module(parent)
    {
        return stdlib::submodules(parent);
    }
    // `foo`, looked for from where the program is: beside it, here.
    let dir = match folder.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    };
    let prefix = parent.map(|p| format!("{p}::")).unwrap_or_default();
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().is_dir())
                .filter(|e| {
                    std::fs::read_dir(e.path())
                        .is_ok_and(|mut files| files.any(|f| f.is_ok_and(|f| is_source(&f.path()))))
                })
                .filter_map(|e| e.file_name().to_str().map(str::to_string))
                // Not `.som`, where generated bindings go: only what a `use` can name.
                .filter(|n| n.starts_with(|c: char| c.is_alphabetic() || c == '_'))
                .map(|n| format!("{prefix}{n}"))
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

fn is_source(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e == toolchain::SOURCE_EXTENSION)
}
