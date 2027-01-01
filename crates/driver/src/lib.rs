//! Runs the compiler: loads a program, then hands it through each pass in order.

mod api;
mod api_diff;
mod build;
pub mod drafted;
mod error;
mod extern_code;
mod extern_dir;
pub mod fresh;
mod headers;
mod imports;
pub mod incremental;
mod libraries;
mod load;
mod loops;
pub mod man;
mod package;
mod pipeline;
mod plan;
mod registry;
mod session;
mod signatures;
mod snapshot;
pub mod stdlib;
pub use api::{api, sources};
pub use api_diff::{
    Change, DEFAULT_VERSION, INITIAL_VERSION, api_changes, changelog, dump_sources, dump_version,
    file_changes, is_label, next_prerelease, next_version, nothing_to_release, plain_diff, release,
    sources_lines, with_build,
};
pub use som_codegen::HOT_VAR;
pub use som_comptime::hide_printing;
pub mod profile;
pub mod shorter;
pub mod suspicious;
pub mod targets;
mod tests;
pub mod timings;
mod tokens;
pub mod toolchain;
mod units;
pub mod unused;
mod unseen;

pub use build::{
    BuildError, BuildOptions, TEST_EXACT_VAR, TEST_FILTER_VAR, WASM_RUNNER, build, build_c, build_units, command, emit_c,
    profile_report, run, web_page,
};
pub use error::{Error, Warning};
pub use headers::{libc_bindings, origins};
pub use imports::{Importable, importable, locate};
pub use libraries::{LibraryError, LibraryWarning, SameAsHeader};
pub use load::{LoadError, load};
pub use package::{
    BuildStep, Dependency, ExternCode, Locked, Package, SystemLibrary, Updated, is_package_file, linked,
    package, package_file, package_name, pinned, read_lock, system_libraries, update,
    version_of,
};
pub use plan::{Line, Plan, Planned, State};
pub use session::{Built, Session, this_build};
pub use som_lexer::highlight;
pub use tests::{FailedAt, Failure, Outcome, TestResult, TestRun, TestRunError, run_tests};
pub use tokens::dump_tokens;

use pipeline::{OnError, Passes, Stopped};
use som_ast::Ast;
use som_mir::Mir;
use som_resolve::{Names, Scopes};
use som_typeck::Typed;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use toolchain::Toolchain;

/// Everything the front end knows about a program that passed all checks so far.
pub struct Checked {
    pub ast: Ast,
    pub names: Names,
    pub typed: Typed,
    pub mir: Mir,
    /// The library files to link: those of the `extern "…"` blocks whose functions the
    /// program still uses after tree shaking. A JavaScript module's (`.js`) isn't linked:
    /// it goes beside the program, for the page to load.
    pub libraries: Vec<PathBuf>,
    /// What it was checked for, and so has to be built with.
    pub toolchain: Toolchain,
    pub warnings: Vec<Warning>,
    pub unproven: LeftUnproven,
    /// Each shader, compiled for the GPU, in the order they're written.
    pub shaders: Vec<Shader>,
    /// What compile-time code opened, its packages' too, as it was.
    pub opened: Vec<session::Opened>,
}

/// How much the program's own `@draft`s leave to be checked as it runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LeftUnproven {
    pub checks: usize,
    /// The functions with any.
    pub functions: usize,
}

/// A shader, compiled for the GPU: what a `shader::vertex`, `shader::fragment` or `shader::compute` asks for.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Shader {
    /// The function's name, without its module: `stripes`.
    pub name: String,
    pub stage: som_lang::Stage,
    /// Its WGSL source, as the request gives it.
    pub wgsl: String,
    /// The name it's swapped by while the program runs (`som run --hot`): its file's and its
    /// function's, or `closure` for a closure, numbered after the first of a file's with the
    /// same, in the order they're written. Unlike `name`, it doesn't move with the lines.
    pub hot: String,
}

/// Why a program didn't pass its checks, with whatever warnings were found on the way.
#[derive(Debug)]
pub struct Failed {
    pub errors: Vec<Error>,
    pub warnings: Vec<Warning>,
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    pub toolchain: Toolchain,
    /// Files' contents to use instead of what's on disk: an editor's unsaved changes.
    pub overlay: HashMap<PathBuf, String>,
    /// The file an editor has open: its module is loaded too, even if nothing uses it yet,
    /// so the file is checked as part of the program.
    pub opened: Option<PathBuf>,
    /// Leave the MIR as lowering made it, once constants are worked out: no folding, and
    /// nothing unused removed. The corpus runs this way with `SOM_NO_OPTIMIZE` set, to show
    /// the optimizer changes no program's behaviour.
    pub no_optimize: bool,
    /// Check for every system, as warnings, the way an editor shows a program; otherwise
    /// only for the toolchain's target, where what it can't do is an error.
    pub every_system: bool,
    /// Build the program's tests: it starts at `som::run_tests`, which runs each `@test`,
    /// instead of at `main`.
    pub test: bool,
    /// Check the standard library and the program's libraries again, rather than reading them
    /// as they were saved: and save them anew.
    pub no_cache: bool,
    /// Note what the prover knows of each integer variable where it's used, for an editor's
    /// hover: `Analysis::known`.
    pub knowledge: bool,
    /// Prove the program's own `@draft`s too, rather than leaving what isn't to be checked as it
    /// runs. A package's are its own to prove.
    pub strict: bool,
    /// Build so that each shader can be swapped while the program runs, by what `som run --hot`
    /// writes into the folder `$SOM_HOT` names (`som_codegen::HOT_VAR`).
    pub hot: bool,
}

/// The folder of the program `file` belongs to: the nearest one around it, its own
/// included, with a `main.som`, or a `@package.som`: a library has no `main.som`. A file in none is
/// a program of its own, in its folder.
/// `@package.som` is no program's: it's checked on its own, as itself.
pub fn program_root(file: &Path) -> PathBuf {
    if is_package_file(file) {
        return file.to_path_buf();
    }
    let folder = file.parent().unwrap_or(file);
    (folder.ancestors())
        .find(|dir| dir.join(toolchain::MAIN_FILE).is_file() || package::package_file(dir).is_some())
        .unwrap_or(folder)
        .to_path_buf()
}

/// Loads `path` and runs every check, stopping after the first pass that reports errors.
pub fn check(path: &Path, options: &Options) -> Result<Checked, Failed> {
    let (ast, errors) = load(path, &options.toolchain);
    if !errors.is_empty() {
        return Err(Failed {
            errors: errors.into_iter().map(Error::Load).collect(),
            warnings: Vec::new(),
        });
    }
    check_loaded(ast, options)
}

/// Like [`check`], with the standard library and packages from `session`, checked for the same
/// system.
pub fn check_on(path: &Path, options: &Options, session: &Session) -> Result<Checked, Failed> {
    let (ast, errors) = load_on_session(session, path, &options.toolchain);
    if !errors.is_empty() {
        return Err(Failed {
            errors: errors.into_iter().map(Error::Load).collect(),
            warnings: Vec::new(),
        });
    }
    check_loaded_on(ast, options, session)
}

/// Loads the program at `path` after `session`'s standard library and packages, as [`load`]
/// would load it.
pub fn load_on_session(
    session: &Session,
    path: &Path,
    toolchain: &toolchain::Toolchain,
) -> (som_ast::Ast, Vec<LoadError>) {
    debug_assert_eq!(session.toolchain.target, toolchain.target);
    timings::time("parse", || {
        loops::written_out(Some(session), toolchain, |elements| {
            load::load_on(&session.ast, path, toolchain, elements)
        })
    })
}

/// Like [`check_loaded`], for a program loaded by [`load_on_session`].
pub fn check_loaded_on(
    ast: som_ast::Ast,
    options: &Options,
    library: &Session,
) -> Result<Checked, Failed> {
    let mut passes = Passes::new(options, OnError::Stop);
    passes.library = Some(library);
    match check_passes(ast, options, &mut passes) {
        Ok(checked) => Ok(Checked {
            warnings: passes.warnings,
            ..checked
        }),
        Err(Stopped) => Err(Failed {
            errors: passes.errors,
            warnings: passes.warnings,
        }),
    }
}

/// Runs every check on a program that loaded without errors.
pub fn check_loaded(ast: Ast, options: &Options) -> Result<Checked, Failed> {
    let mut passes = Passes::new(options, OnError::Stop);
    match check_passes(ast, options, &mut passes) {
        Ok(checked) => Ok(Checked {
            warnings: passes.warnings,
            ..checked
        }),
        Err(Stopped) => Err(Failed {
            errors: passes.errors,
            warnings: passes.warnings,
        }),
    }
}

pub(crate) fn check_passes(ast: Ast, options: &Options, passes: &mut Passes) -> Result<Checked, Stopped> {
    let mut front = passes.front(ast)?;
    let mut mir = passes.back(&mut front)?.expect("no errors, so lowered");
    // Before the optimizer shakes out the shaders nothing uses.
    let shaders = timings::time("shaders", || passes.shaders(&mut mir))?;
    if options.test
        && let Some(tests) = mir.tests
    {
        for func in mir.funcs.iter_mut() {
            func.is_entry = false;
        }
        mir.funcs[tests].is_entry = true;
        // What ends the program by what `main` gives isn't called: `main` isn't.
        mir.main_exit = None;
    }
    if !options.no_optimize {
        timings::time("optimize", || som_optimize::optimize(&mut mir));
    }
    // Tree shaking may have removed every function a library was declared for.
    let used: HashSet<&PathBuf> = mir
        .funcs
        .iter()
        .filter_map(|f| f.library.as_ref())
        .collect();
    let libraries = (front.libraries.into_iter())
        .filter(|l| used.contains(l))
        .collect();
    let mut opened = passes.library.map_or(Vec::new(), |l| l.opened.clone());
    for path in som_comptime::opened() {
        if !opened.iter().any(|o| o.path() == path) {
            opened.push(session::Opened::now(path));
        }
    }
    Ok(Checked {
        opened,
        ast: front.ast,
        names: front.names,
        typed: front.typed,
        mir,
        libraries,
        toolchain: options.toolchain.clone(),
        warnings: Vec::new(),
        unproven: passes.unproven,
        shaders,
    })
}

/// Everything known about a program, even one with errors. For editor tooling,
/// which needs names and types for the parts that do make sense.
pub struct Analysis {
    pub ast: Ast,
    pub names: Names,
    /// What each module sees by name: what completion offers.
    pub scopes: Scopes,
    pub typed: Typed,
    /// Only present when every check before lowering passed.
    pub mir: Option<Mir>,
    pub errors: Vec<Error>,
    pub warnings: Vec<Warning>,
    /// What the prover knows of each integer variable where it's used, when `Options::knowledge`.
    pub known: HashMap<som_ast::Id<som_ast::Expr>, som_prove::knowledge::Knowledge>,
}

/// Loads `path` and runs as many passes as possible. Loading, name resolution and
/// type checking always run; lowering and borrow checking only if they found nothing.
pub fn analyze(path: &Path, options: &Options) -> Analysis {
    if is_package_file(path) {
        return analyze_package(path, options);
    }
    // The standard library and the program's libraries, checked once, unless it's the program
    // or one of its files has unsaved changes: then it's checked with the program, which says
    // what's wrong in it. So is a library with unsaved changes.
    let editing_std = options.overlay.keys().any(|file| stdlib::contains(file));
    let library = (!stdlib::contains(path) && !editing_std)
        .then(|| Session::shared(path, options))
        .flatten();
    let (ast, load_errors) = loops::written_out(library.as_deref(), &options.toolchain, |elements| {
        let opened = options.opened.as_deref();
        match &library {
            Some(library) => load::load_on_with(
                &library.ast,
                path,
                &options.toolchain,
                &options.overlay,
                opened,
                elements,
            ),
            None => load::load_with(path, &options.toolchain, &options.overlay, opened, elements),
        }
    });
    analyze_loaded(ast, load_errors, library.as_deref(), options)
}

/// [`analyze`] of a `@package.som`: after the standard library alone, as it's checked.
fn analyze_package(file: &Path, options: &Options) -> Analysis {
    let library = Session::std_only(file.parent().unwrap_or(file), options);
    let (ast, errors) = match &library {
        Some(library) => {
            load::load_package_on(&library.ast, file, &options.toolchain, &options.overlay)
        }
        None => {
            let (std, errors) = load::load_std(&options.toolchain);
            let (ast, more) =
                load::load_package_on(&std, file, &options.toolchain, &options.overlay);
            (ast, errors.into_iter().chain(more).collect())
        }
    };
    let mut analysis = analyze_loaded(ast, errors, library.as_ref(), options);
    // What it says its package uses, if it says it: that it's there, where the editor can say so.
    if analysis.errors.is_empty() {
        analysis.errors.extend(package::verify(file, options));
    }
    analysis
}

/// Every pass on `ast`, going on past errors, after `library` if it's given.
fn analyze_loaded(
    ast: Ast,
    load_errors: Vec<LoadError>,
    library: Option<&Session>,
    options: &Options,
) -> Analysis {
    let mut passes = Passes::new(options, OnError::Continue);
    passes.library = library;
    let continuing = "the pipeline doesn't stop when continuing past errors";
    let _ = passes.report(load_errors.into_iter().map(Error::Load));
    let Ok(mut front) = passes.front(ast) else {
        unreachable!("{continuing}")
    };
    let Ok(mir) = passes.back(&mut front) else {
        unreachable!("{continuing}")
    };
    // Shaders are checked as written, as the editor shows them.
    let mut mir = mir;
    if let Some(mir) = &mut mir
        && passes.errors.is_empty()
    {
        let Ok(_) = passes.shaders(mir) else {
            unreachable!("{continuing}")
        };
    }
    Analysis {
        ast: front.ast,
        names: front.names,
        scopes: front.scopes,
        typed: front.typed,
        mir,
        errors: passes.errors,
        warnings: passes.warnings,
        known: passes.known,
    }
}
