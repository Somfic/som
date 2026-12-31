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

use crate::loops::Elements;
use crate::toolchain::{self, Toolchain};
use crate::{stdlib, targets};

#[derive(Debug)]
pub enum LoadError {
    /// What an `@for` among items goes through can't be worked out.
    Loop(Box<crate::Error>),
    /// It's worked out, and isn't a list of what can be written out.
    LoopOverOther {
        gives: String,
        span: Span,
    },
    HeaderNotFound {
        header: String,
        span: Span,
        searched: Vec<PathBuf>,
        /// What Homebrew calls the library, if the package says it has to be installed.
        brew: Option<String>,
    },
    /// `use extern "raylib"` in a package whose `@package.som` doesn't say it uses raylib.
    UndeclaredLibrary {
        library: String,
        /// The header it's imported from, if one is.
        header: Option<String>,
        span: Span,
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
        /// The modules from `name` round to `name` again, each using the next.
        cycle: Vec<String>,
        span: Span,
    },
    /// One name for two folders: in one program, a name is one library.
    PackageConflict {
        name: String,
        first: PathBuf,
        second: PathBuf,
        span: Span,
    },
    NoStandardLibrary {
        searched: Vec<PathBuf>,
        span: Span,
    },
    /// What a `@package.som` says it uses, a package or C code, that's wrong: it can't be found or
    /// fetched, or a file it names isn't there. The message says all of it.
    BadDependency {
        file: PathBuf,
        message: String,
        /// Where the `@package.som` says it, as text, if it could be found.
        span: Option<Span>,
    },
    /// A command a `@package.som` builds its C libraries with, which failed.
    BuildFailed {
        file: PathBuf,
        command: String,
        status: String,
        output: String,
    },
    /// What's wrong in the `@package.som` of the program or a library it uses.
    Package(Box<crate::Error>),
    /// `use json` in `@package.som`, which is read before any package it names is found.
    ManifestUsesPackage {
        name: String,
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
                    Diagnostic::error(msg!["can't find module ", m::module(name)]).with_label(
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
                        .with_advice(msg!["did you mean ", m::module(close), "?"])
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
                    d = d.with_reason(hint);
                }
                // Libraries aren't looked for: where one is is said, once, at the root.
                if !stdlib::is_std_module(name) && !name.contains("::") {
                    d = d.with_reason(msg![
                        "a package says what it uses in its ",
                        m::code(som_lang::PACKAGE_FILE),
                        ": ",
                        m::code("uses: [package(\"name\", \"0.1\")]"),
                        ", ",
                        m::code("uses: [local(\"path\")]"),
                        " or ",
                        m::code("uses: [git(\"github.com/owner/repo\", \"v1\")]")
                    ]);
                }
                // What people look for in the standard library is at its root, for everyone.
                if stdlib::is_std_module(name) {
                    d = d.with_reason(msg![
                        m::code("List"),
                        ", ",
                        m::code("Map"),
                        ", ",
                        m::code("string"),
                        ", traits such as ",
                        m::code("Hash"),
                        ", ",
                        m::code("Eq"),
                        " and ",
                        m::code("Display"),
                        ", and the rest of ",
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
                Diagnostic::error("can't find the standard library")
                    .with_label(Label::primary(span.clone(), "needed here"))
                    .with_reason(msg![
                        "looked in ",
                        searched.join(", ")
                    ])
                    .with_advice(msg![
                        "set ",
                        m::code("SOM_STD"),
                        " to its folder"
                    ])
            }
            LoadError::CircularDependency { name, cycle, span } => {
                let mut ring = msg![];
                for (i, module) in cycle.iter().enumerate() {
                    ring.push(if i == 0 { "" } else { ", which uses " });
                    ring.push(m::module(module));
                }
                ring.push(", which uses ");
                ring.push(m::module(name));
                let d = Diagnostic::error(msg!["module ", m::module(name), " depends on itself"])
                    .with_label(Label::primary(span.clone(), "this completes a cycle"));
                match cycle.len() > 1 {
                    true => d.with_reason(ring),
                    false => d,
                }
            }
            LoadError::BadDependency {
                file,
                message,
                span,
            } => {
                let (title, why, instead) = clauses(message);
                let d = Diagnostic::error(title);
                let d = match span {
                    Some(span) => d.with_label(Label::primary(span.clone(), why.unwrap_or_default())),
                    None => why
                        .map_or(d.clone(), |why| d.with_reason(why))
                        .with_reason(msg!["in ", m::path(file.display())]),
                };
                instead.map_or(d.clone(), |instead| d.with_advice(instead))
            }
            LoadError::BuildFailed {
                file,
                command,
                status,
                output,
            } => {
                let mut d = Diagnostic::error(msg![
                    m::command(command),
                    format!(" failed ({status}), building what "),
                    m::path(file.display()),
                    " says to"
                ]);
                d.trace = output.trim().lines().map(str::to_string).collect();
                d
            }
            LoadError::Package(error) => error.to_diagnostic(),
            LoadError::ManifestUsesPackage { name, span } => Diagnostic::error(msg![
                m::code(som_lang::PACKAGE_FILE),
                " can only use the standard library"
            ])
            .with_label(Label::primary(
                span.clone(),
                msg![m::module(name), " isn't part of it"],
            ))
            .with_reason(msg![
                "it's read before the packages it names are found, so it can't use one of them"
            ]),
            LoadError::PackageConflict {
                name,
                first,
                second,
                span,
            } => Diagnostic::error(msg![
                "package ",
                m::module(name),
                " is two different folders"
            ])
            .with_label(Label::primary(
                span.clone(),
                msg!["here, ", m::path(second.display())],
            ))
            .with_reason(msg![
                "it's already ",
                m::path(first.display()),
                ": in a program, a name is one package"
            ]),
            LoadError::Io { path, message } => Diagnostic::error(msg![
                "can't read ",
                m::path(path.display()),
                format!(": {message}")
            ]),
            LoadError::Parse(error) => error.to_diagnostic(),
            LoadError::Loop(error) => error.to_diagnostic(),
            LoadError::LoopOverOther { gives, span } => Diagnostic::error(msg![
                m::code("@for"),
                " can't write out ",
                m::code(gives)
            ])
            .with_label(Label::primary(span.clone(), "what it goes through"))
            .with_reason(msg![
                "it goes through an array or a ",
                m::code("List"),
                ", of text, whole numbers, ",
                m::code("bool"),
                "s, or structs of those"
            ]),
            LoadError::HeaderNotFound {
                header,
                span,
                searched,
                brew,
            } => {
                let mut looked = msg!["looked in "];
                for (i, dir) in searched.iter().enumerate() {
                    looked.push(if i == 0 { "" } else { ", " });
                    looked.push(m::path(dir.display()));
                }
                let d = Diagnostic::error(msg!["can't find header ", m::path(header)])
                    .with_label(Label::primary(span.clone(), ""))
                    .with_reason(looked);
                match brew {
                    Some(brew) => d.with_advice(crate::package::install_hint(brew)),
                    None => d,
                }
            }
            LoadError::UndeclaredLibrary {
                library,
                header,
                span,
            } => {
                let usual = format!("{library}.h");
                let entry = match header {
                    Some(header) if *header != usual => {
                        format!("Dependency::System {{ name: \"{library}\", header: \"{header}\" }}")
                    }
                    _ => format!("system(\"{library}\")"),
                };
                Diagnostic::error(msg![
                    "the package doesn't say it uses the library ",
                    m::path(library)
                ])
                .with_label(Label::primary(
                    span.clone(),
                    msg!["not in its ", m::code(som_lang::PACKAGE_FILE)],
                ))
                .with_advice(msg![
                    "add ",
                    m::code(entry),
                    " to its ",
                    m::code("uses"),
                    ", and then it's ",
                    m::code(format!("use {library}"))
                ])
            }
            LoadError::HeaderFailed {
                header,
                span,
                message,
            } => Diagnostic::error(msg!["can't import ", m::path(header)])
                .with_label(Label::primary(span.clone(), message.clone())),
        }
    }
}

/// Loads the program at `path` (a file or a directory) and everything it uses.
pub fn load(path: &Path, toolchain: &Toolchain) -> (Ast, Vec<LoadError>) {
    crate::timings::time("parse", || {
        crate::loops::written_out(None, toolchain, |elements| {
            load_with(path, toolchain, &HashMap::new(), None, elements)
        })
    })
}

/// Like [`load`], reading files in `overlay` from there instead of from disk: an
/// editor's unsaved changes. With `opened`, a file in one of the program's folders, its
/// module is loaded too, whether anything uses it or not.
pub fn load_with(
    path: &Path,
    toolchain: &Toolchain,
    overlay: &HashMap<PathBuf, String>,
    opened: Option<&Path>,
    elements: &Elements,
) -> (Ast, Vec<LoadError>) {
    // `.build/imports/raylib.som` is generated for the program around the build folder, so
    // it's that program that gets loaded, not one of its own in `imports/`.
    let program = generated_for(path);
    let path = program.as_deref().unwrap_or(path);

    let mut loader = Loader::new(toolchain, overlay);
    loader.ast.elements = elements.clone();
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
pub fn load_on(
    std: &Ast,
    path: &Path,
    toolchain: &Toolchain,
    elements: &Elements,
) -> (Ast, Vec<LoadError>) {
    load_on_with(std, path, toolchain, &HashMap::new(), None, elements)
}

/// A program with nothing in it, loaded after `base`: what a program's packages are lowered with on
/// their own.
pub fn nothing_on(base: &Ast, root: &Path, toolchain: &Toolchain) -> Ast {
    let mut loader = Loader::after(base, toolchain, &HashMap::new());
    loader.ast.add_module("", root.to_path_buf());
    loader.ast
}

/// [`load_on`], as [`load_with`] is to [`load`].
pub fn load_on_with(
    std: &Ast,
    path: &Path,
    toolchain: &Toolchain,
    overlay: &HashMap<PathBuf, String>,
    opened: Option<&Path>,
    elements: &Elements,
) -> (Ast, Vec<LoadError>) {
    let program = generated_for(path);
    let path = program.as_deref().unwrap_or(path);
    let mut loader = Loader::after(std, toolchain, overlay);
    loader.ast.elements = elements.clone();
    loader.root = folder_of(path);
    loader.load_program(path, opened, false);
    (loader.ast, loader.errors)
}

/// The package `@package.som` at `file` says it is, loaded after `std`, the standard library
/// alone as [`load_std`] loads it: its items, and its loose statements as `@package`'s body.
/// It can only use the standard library: it's read before the packages it names are found.
pub fn load_package_on(
    std: &Ast,
    file: &Path,
    toolchain: &Toolchain,
    overlay: &HashMap<PathBuf, String>,
) -> (Ast, Vec<LoadError>) {
    let mut loader = Loader::after(std, toolchain, overlay);
    loader.root = folder_of(file);
    let root = loader.ast.add_module("", loader.root.clone());
    let source = match overlay.get(file) {
        Some(text) => Ok(Source::from_raw_at(text.as_str(), file)),
        None => Source::from_file(file),
    };
    match source {
        Ok(source) => {
            let errors = som_parser::parse_package(Arc::new(source), &mut loader.ast, root);
            loader
                .errors
                .extend(errors.into_iter().map(LoadError::Parse));
        }
        Err(err) => loader.errors.push(LoadError::Io {
            path: file.to_path_buf(),
            message: err.to_string(),
        }),
    }
    for item in &loader.ast.modules[root].items {
        if let Item::Use(used) = item
            && !som_lang::is_std_module(&used.path.to_string())
        {
            loader.errors.push(LoadError::ManifestUsesPackage {
                name: used.path.to_string(),
                span: used.path.span(),
            });
        }
    }
    if loader.errors.is_empty() {
        loader.load_uses(root);
    }
    (loader.ast, loader.errors)
}

/// The libraries the program at `path` uses, which aren't the program's own modules: each by
/// its name and folder (`wgpu`, `../wgpu`), in the order they're first used. What else is
/// wrong with it is found when it's loaded.
pub fn packages_used(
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
    loader.declare(root);
    loader.import_headers(root);
    loader.load_uses(root);
    loader.libraries.unwrap_or_default()
}

/// The libraries library `folder` uses, as [`packages_used`] gives a program's.
pub fn package_uses(
    name: &str,
    folder: &Path,
    root: &Path,
    toolchain: &Toolchain,
) -> Vec<(String, PathBuf)> {
    let mut loader = Loader::new(toolchain, &HashMap::new());
    loader.root = root.to_path_buf();
    loader.libraries = Some(Vec::new());
    loader.load_module_as(name.to_string(), folder, nowhere(), name, true, false);
    let mut used = loader.libraries.unwrap_or_default();
    used.retain(|(n, _)| n != name);
    used
}

/// Library `name`, in `folder`, loaded after `base`: the standard library and the libraries
/// it uses, loaded and checked for the same system. Headers are imported for the program in
/// `root`, which it's loaded for.
pub fn load_unit_on(
    base: &Ast,
    name: &str,
    folder: &Path,
    root: &Path,
    toolchain: &Toolchain,
    elements: &Elements,
) -> (Ast, Vec<LoadError>) {
    let mut loader = Loader::after(base, toolchain, &HashMap::new());
    loader.ast.elements = elements.clone();
    loader.root = root.to_path_buf();
    loader.load_module_as(name.to_string(), folder, nowhere(), name, true, false);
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
        loader.ast.profiling = toolchain.profiling;
        loader.ast.profile_only = toolchain.profile_only.clone();
        loader.ast.check_proofs = toolchain.check_proofs;
        loader
    }

    /// One that goes on after `base`, the units checked before: its modules are loaded, and
    /// so are the headers imported into them.
    fn after(base: &Ast, toolchain: &Toolchain, overlay: &HashMap<PathBuf, String>) -> Loader {
        let mut loader = Loader::new(toolchain, overlay);
        loader.ast = base.clone();
        loader.ast.profiling = toolchain.profiling;
        loader.ast.profile_only = toolchain.profile_only.clone();
        loader.ast.check_proofs = toolchain.check_proofs;
        loader.ast.loops.clear();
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
        self.load_module(
            som_lang::PRELUDE_MODULE.into(),
            &root_folder,
            nowhere(),
            std,
            false,
        );
        let errors = som_parser::settle_impls(&mut self.ast);
        self.errors.extend(errors.into_iter().map(LoadError::Parse));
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
            self.name_package(root, path);
            self.declare(root);
            self.import_headers(root);
            self.load_uses(root);
            let folder = if path.is_dir() {
                path.to_path_buf()
            } else {
                folder_of(path).to_path_buf()
            };
            if self.toolchain.every_module && path.is_dir() {
                self.load_modules_in(root, &folder, "");
            }
            // The open file's module, named after its folder within the program: `help`.
            if let Some(file) = opened
                && let Some(folder) = file.parent()
                && let Ok(within) = folder.strip_prefix(folder_of(path))
                && !within.as_os_str().is_empty()
            {
                let unit = self.ast.modules[root].unit.clone();
                let name: Vec<String> = (Some(unit.to_string()).filter(|unit| !unit.is_empty()).into_iter())
                    .chain(within.components().map(|c| c.as_os_str().to_string_lossy().into_owned()))
                    .collect();
                self.load_module(name.join("::"), folder, nowhere(), &unit, false);
            }
        }
        self.expand(!in_std);
    }

    /// Gives the module `root` of the package in the folder `path`, checked or tested on its own, the
    /// package's name: its modules call it as those of others do, `blender::pick` in
    /// `blender::transpile`. One with a `main` is a program, which nothing calls by its name.
    fn name_package(&mut self, root: som_ast::ModuleId, path: &Path) {
        let runs = (self.ast.modules[root].items.iter())
            .any(|item| matches!(item, Item::Func(f) if *self.ast.funcs[*f].name.name == *"main"));
        if runs || !path.is_dir() || crate::package::package_file(path).is_none() {
            return;
        }
        if let Some(name) = crate::package::name(path, &self.package_options()) {
            self.ast.modules[root].unit = (&*name).into();
        }
    }

    /// The modules in `folder`, one of those of the program whose root is `root` and called `within`,
    /// that nothing uses: every folder with som files in it, but those of programs and packages of
    /// their own.
    fn load_modules_in(&mut self, root: som_ast::ModuleId, folder: &Path, within: &str) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        let mut folders: Vec<PathBuf> = (entries.flatten().map(|e| e.path()))
            .filter(|p| p.is_dir() && !p.join(som_lang::PACKAGE_FILE).exists())
            .collect();
        folders.sort();
        for folder in folders {
            let Some(name) = folder.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            // `.build`, `.git`.
            if name.starts_with('.') {
                continue;
            }
            let within = match within {
                "" => name.to_string(),
                _ => format!("{within}::{name}"),
            };
            let has_som = (std::fs::read_dir(&folder).into_iter().flatten().flatten())
                .any(|e| is_source(&e.path()));
            let at = folder.canonicalize().ok();
            let loaded = (self.ast.modules.iter())
                .any(|m| at.is_some() && m.path.canonicalize().ok() == at);
            if has_som && !loaded {
                // A package's own are called as others call them, `blender::transpile`.
                let unit = self.ast.modules[root].unit.clone();
                let name = match &*unit {
                    "" => within.clone(),
                    unit => format!("{unit}::{within}"),
                };
                self.load_module(name, &folder, nowhere(), &unit, false);
            }
            self.load_modules_in(root, &folder, &within);
        }
    }

    /// With `new_unit`, this unit's impls get their parameters, and the earlier units' `@for` over a generic `T` are written out for this
    /// unit's structs too; then this unit's own `@for v in Kind { … }`, now that every module, and `Kind`,
    /// is loaded.
    fn expand(&mut self, new_unit: bool) {
        if new_unit {
            let errors = som_parser::settle_impls(&mut self.ast);
            self.errors.extend(errors.into_iter().map(LoadError::Parse));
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
    /// The modules whose `use`s are being followed, each in the one before.
    loading: Vec<String>,
    /// Where each unit says its libraries are (`use wgpu from "…";`, at its root), by the
    /// unit: empty for the program.
    declared: HashMap<String, HashMap<String, PathBuf>>,
    /// The C libraries the `@package.som` of each unit that has one says it uses, `use jolt`.
    externs: HashMap<String, Vec<crate::package::UsedLibrary>>,
    /// The folder of each unit, which its `use`s are written from.
    homes: HashMap<String, PathBuf>,
    toolchain: Toolchain,
    /// Library modules whose header has been imported.
    imported: HashSet<String>,
    overlay: HashMap<PathBuf, String>,
    /// The program's folder, where imported headers are cached.
    root: PathBuf,
    /// Only finding which libraries are used ([`packages_used`]): they're put here instead of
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

    /// Loads what the `use`s of `module` name: a package its unit declares in its `@package.som`,
    /// `use wgpu`, or a module of its own unit, by where it is in the unit's folder, whichever
    /// folder the `use` is in.
    fn load_uses(&mut self, module: som_ast::ModuleId) {
        let unit = self.ast.modules[module].unit.clone();
        let mut paths: Vec<som_ast::Path> = Vec::new();
        for item in &self.ast.modules[module].items {
            if let Item::Use(u) = item {
                paths.push(u.path.clone());
            }
        }
        paths.extend(self.ast.modules[module].block_uses.iter().cloned());
        let mut uses: Vec<(String, PathBuf, Span, bool)> = Vec::new();
        for path in &paths {
            let written = path.to_string();
            let (name, target, declared) = self.resolve(&unit, path);
            if name != written {
                let called = &mut self.ast.modules[module].called;
                called.insert(written.into(), name.as_str().into());
            }
            uses.push((name, target, path.span(), declared));
        }
        for (name, path, span, declared) in uses {
            // The unit itself, `use shelf` in one of its modules, is being loaded.
            if !declared && *name == *unit && !unit.is_empty() {
                continue;
            }
            // `use deep` in `inner`, where that's `use inner::deep`.
            let beside = (name.split("::")).fold(self.ast.modules[module].path.clone(), |p, part| p.join(part));
            if !declared
                && !path.is_dir()
                && beside.is_dir()
                && !stdlib::is_std_module(&name)
                && !self.loaded.contains(&name)
                && let Some(within) = (self.homes.get(&*unit)).and_then(|home| beside.strip_prefix(home).ok())
            {
                let within: Vec<_> = within.iter().map(|part| part.to_string_lossy()).collect();
                let nearby = vec![within.join("::")];
                self.errors.push(LoadError::ModuleNotFound { name, path, span, nearby });
                continue;
            }
            self.load_module(name, &path, span, &unit, declared);
        }
    }

    /// The name of the module `path` names in a `use` of `unit`, where it is, and whether it's in
    /// a package the unit declares: the first part of the path names it. A module of the unit's own
    /// has one name, `shelf::inner`, whether the `use` says that or `inner`; the program's is `inner`.
    fn resolve(&mut self, unit: &str, path: &som_ast::Path) -> (String, PathBuf, bool) {
        let written = path.to_string();
        let parts: Vec<&str> = path.segments.iter().map(|s| &*s.name).collect();
        let below = |root: &Path, parts: &[&str]| parts.iter().fold(root.to_path_buf(), |p, s| p.join(s));
        let Some(&first) = parts.first() else {
            return (written, PathBuf::new(), false);
        };
        let declared = self.declared.get(unit).and_then(|packages| packages.get(first));
        if let Some(root) = declared {
            return (written, below(root, &parts[1..]), true);
        }
        let home = self.homes.get(unit).cloned().unwrap_or_default();
        let target = below(&home, &parts);
        if *unit == *som_ast::STD_UNIT || stdlib::is_std_module(first) {
            return (written, target, false);
        }
        let named = |parts: &[&str]| match unit {
            "" => parts.join("::"),
            unit => [&[unit], parts].concat().join("::"),
        };
        if target.is_dir() {
            return (named(&parts), target, false);
        }
        // A C library, whose header is imported already.
        if self.loaded.contains(&written) {
            return (written, target, false);
        }
        if first == unit || (unit.is_empty() && parts.len() > 1 && self.program_is_called(first, &home)) {
            return (named(&parts[1..]), below(&home, &parts[1..]), false);
        }
        (written, target, false)
    }

    /// Whether the `@package.som` of the program in `home` says it's called `name`.
    fn program_is_called(&self, name: &str, home: &Path) -> bool {
        crate::package::package_file(home).is_some()
            && crate::package::name(home, &self.package_options()).is_some_and(|called| *called == *name)
    }

    /// What a `@package.som` is checked with: this loader's system, and the editor's text.
    fn package_options(&self) -> crate::Options {
        crate::Options {
            toolchain: self.toolchain.clone(),
            overlay: self.overlay.clone(),
            ..Default::default()
        }
    }

    /// The packages `module`, the root of its unit, declares, which the rest of the unit uses
    /// by name: the ones its folder's `@package.som` says it uses.
    fn declare(&mut self, module: som_ast::ModuleId) {
        let unit = self.ast.modules[module].unit.to_string();
        let folder = self.ast.modules[module].path.clone();
        // A folder of a package checked by itself is still in the package.
        let home = (tidy(&folder).ancestors())
            .find(|folder| crate::package::package_file(folder).is_some())
            .map_or_else(|| folder.clone(), Path::to_path_buf);
        crate::package::settle(&home, &self.root, &self.package_options());
        self.declare_dependencies(&unit, &home);
        self.homes.entry(unit).or_insert(home);
    }

    /// The packages `folder`'s `@package.som` says `unit` uses, declared for it.
    fn declare_dependencies(&mut self, unit: &str, folder: &Path) {
        if let Some(externs) = crate::package::externs(folder, &self.package_options()) {
            self.externs.insert(unit.to_string(), externs);
        }
        match crate::package::dependencies(folder, &self.root, &self.package_options()) {
            Ok(found) => {
                let declared = self.declared.entry(unit.to_string()).or_default();
                for found in found {
                    declared.entry(found.name).or_insert(found.folder);
                }
            }
            Err(errors) => self.errors.extend(errors.into_iter().map(|e| match e {
                crate::Error::Load(e) => e,
                e => LoadError::Package(Box::new(e)),
            })),
        }
    }

    /// Whether package `name`, at `folder`, is another's: the same name for another folder. Of
    /// the packages loaded, and found when finding which are used.
    fn clash(&self, name: &str, folder: &Path, span: &Span) -> Option<LoadError> {
        if name.contains("::") {
            return None;
        }
        let loaded = (self.ast.modules.iter())
            .filter(|m| *m.name == *m.unit && !m.unit.is_empty() && *m.unit != *som_ast::STD_UNIT)
            .map(|m| (m.name.to_string(), m.path.clone()));
        let found = self.libraries.iter().flatten().cloned();
        for (other, path) in loaded.chain(found) {
            if other == name && path != folder {
                return Some(LoadError::PackageConflict {
                    name: name.to_string(),
                    first: path,
                    second: folder.to_path_buf(),
                    span: span.clone(),
                });
            }
        }
        None
    }

    /// Imports the C headers `module` names, before its `use`s are followed, so `use raylib;`
    /// finds the imported module.
    fn import_headers(&mut self, module: som_ast::ModuleId) {
        self.extern_uses(module);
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

    /// `use sdl3`, of a C library the `@package.som` of the module's unit says it uses, is `use extern "SDL3" from
    /// "SDL3/SDL.h" as sdl3`, with what it says of it. An installed library it doesn't say is an error.
    fn extern_uses(&mut self, module: som_ast::ModuleId) {
        let unit = self.ast.modules[module].unit.to_string();
        let Some(externs) = self.externs.get(&unit) else {
            return;
        };
        for item in &mut self.ast.modules[module].items {
            if let Item::Extern(block) = item
                && let (Some(library), Some(span)) = (&block.library, &block.library_span)
                && library != crate::headers::LIBC
                && library != som_lang::GPU_BUILTINS_LIBRARY
                && !som_lang::is_js_module(library)
                && !crate::libraries::is_path(library)
                && !externs.iter().any(|used| used.library == *library)
            {
                self.errors.push(LoadError::UndeclaredLibrary {
                    library: library.clone(),
                    header: block.header.as_ref().map(|(header, _)| header.clone()),
                    span: span.clone(),
                });
            }
            let Item::Use(used) = item else {
                continue;
            };
            let [first] = &used.path.segments[..] else {
                continue;
            };
            let Some(library) = externs.iter().find(|library| *library.name == *first.name) else {
                continue;
            };
            let span = first.span.clone();
            // The module is named as the library is, and the program names it as `@package.som` does.
            let renamed = (library.name != library.library).then(|| first.clone());
            let (public, alias, all) = (used.public, used.alias.clone().or(renamed), used.all.clone());
            *item = Item::Extern(som_ast::Extern {
                span: span.clone(),
                library: Some(library.library.clone()),
                library_span: Some(span.clone()),
                header: Some((library.header.clone(), span)),
                use_module: true,
                public,
                alias,
                all,
                module: None,
                funcs: Vec::new(),
            });
        }
    }

    /// `unit` is the one of the module whose `use` it is: a module of its own folder is part
    /// of it. `declared` if it's in a library that unit declares.
    fn load_module(&mut self, name: String, folder: &Path, span: Span, unit: &str, declared: bool) {
        let record = self.libraries.is_some();
        self.load_module_as(name, folder, span, unit, declared, record);
    }

    /// With `record`, a library is put in the libraries found instead of loaded.
    fn load_module_as(
        &mut self,
        name: String,
        folder: &Path,
        span: Span,
        unit: &str,
        declared: bool,
        record: bool,
    ) {
        if declared && let Some(clash) = self.clash(&name, folder, &span) {
            self.errors.push(clash);
            return;
        }
        if self.loaded.contains(&name) {
            return;
        }
        if record && (stdlib::is_std_module(&name) || declared) {
            let library = name.split("::").next().unwrap_or(&name);
            if declared
                && let Some(root) = self.declared.get(unit).and_then(|d| d.get(library))
                && let Some(libraries) = &mut self.libraries
                && !libraries.iter().any(|(l, _)| l == library)
            {
                libraries.push((library.to_string(), root.clone()));
            }
            return;
        }
        if let Some(at) = self.loading.iter().position(|loading| *loading == name) {
            // The standard library's modules use each other; names resolve whatever the order.
            if stdlib::is_std_module(&name) {
                return;
            }
            let cycle = self.loading[at..].to_vec();
            self.errors
                .push(LoadError::CircularDependency { name, cycle, span });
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
        } else if declared && folder.is_dir() {
            // A library its unit declares, `use wgpu from "…";`, or a module inside it.
            let library = name.split("::").next().unwrap_or(&name);
            let module = self.ast.add_module(name.as_str(), folder.to_path_buf());
            self.ast.modules[module].unit = library.into();
            self.load_dir(module, folder);
            if name == library {
                self.declare(module);
            } else if let Some(root) = self
                .declared
                .get(unit)
                .and_then(|d| d.get(library))
                .cloned()
            {
                // Reached through a module of its own, `use rndr::scene`: what it uses is still
                // what its `@package.som` says.
                self.homes.entry(library.to_string()).or_insert_with(|| root.clone());
                self.declare_dependencies(library, &root);
            }
            module
        } else if folder.is_dir() {
            let module = self.ast.add_module(name.as_str(), folder.to_path_buf());
            self.ast.modules[module].unit = unit.into();
            self.load_dir(module, folder);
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

        self.loading.push(name.clone());
        self.import_headers(module);
        self.load_uses(module);
        self.loading.pop();
        self.loaded.insert(name.clone());
        // A standard library module comes with the ones inside it: `use som;` gives
        // `som::data::String`.
        for child in stdlib::submodules(&name) {
            self.load_module(child, folder, span.clone(), unit, false);
        }
    }
}

/// `path` as an absolute one, with its `.` and `..` taken out, without asking the file system
/// (a link isn't followed): where a library is, however it's written.
pub(crate) fn tidy(path: &Path) -> PathBuf {
    use std::path::Component;
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut tidy = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                tidy.pop();
            }
            other => tidy.push(other),
        }
    }
    tidy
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

/// A file of the program's: `@package.som` says what the package is, and isn't one.
pub(crate) fn is_source(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e == toolchain::SOURCE_EXTENSION)
        && path.file_name().is_none_or(|n| n != som_lang::PACKAGE_FILE)
}

/// What's said of a package, as its headline, why, and what to do: `can't find repository `x`: it
/// needs a login`, with what to do on a line of its own. A `: ` in a path or a name, between
/// backticks, isn't where it ends.
fn clauses(message: &str) -> (&str, Option<&str>, Option<&str>) {
    let (said, instead) = match message.split_once('\n') {
        Some((said, instead)) => (said, Some(instead)),
        None => (message, None),
    };
    let ends = (said.match_indices(": ")).find(|(at, _)| said[..*at].matches('`').count() % 2 == 0);
    match ends {
        Some((at, _)) => (&said[..at], Some(&said[at + 2..]), instead),
        None => (said, None, instead),
    }
}

#[cfg(test)]
mod tests {
    use super::clauses;

    #[test]
    fn a_package_error_is_split_outside_names() {
        assert_eq!(
            clauses("can't find folder `C: x`: relative to it"),
            ("can't find folder `C: x`", Some("relative to it"), None)
        );
        assert_eq!(
            clauses("can't find `x`\ndid you mean `y`?"),
            ("can't find `x`", None, Some("did you mean `y`?"))
        );
    }
}
