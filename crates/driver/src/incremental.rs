//! A program built again and again by one process (`som build --watch`), doing after an edit only
//! what the edit asks for.
//!
//! What its packages are is kept in memory: the [`Session`] they're checked in, and the *base*,
//! all the program reaches of them, lowered, checked, optimized and compiled once
//! (see `som_lower::base`). After an edit to the program its own self.folders != earlier.folders && earlier.files.iter().all(|file| self.files.binary_search(file).is_ok())s are loaded and checked
//! as in any build, by the same passes with nothing left out, and only its own functions are
//! lowered, checked and compiled, and linked with the base's objects. A change to a package, or
//! to anything else the base was made of, makes it again.

use crate::build::BuildError;
use crate::pipeline::{self, How, OnError, Passes, Stopped};
use crate::session::{Chain, Opened, collect_files};
use crate::timings::time_in;
use crate::{BuildOptions, Checked, Error, Failed, Options, Session, Shader, load, units};
use som_lower::{Kept, Part, Roots};
use som_mir::{FuncId, Mir};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// How many C files the base is cut into, and the program's own functions.
const BASE_UNITS: usize = 64;
const UNITS: usize = 64;

/// A program that's built again as it's edited.
pub struct Incremental {
    path: PathBuf,
    options: Options,
    packages: Option<Packages>,
    went_on: bool,
}

/// What's kept of a program's packages.
struct Packages {
    /// Every file they're made of, as it was when they were read.
    files: Files,
    session: Session,
    base: Option<Base>,
}

/// All a program reaches of its packages, compiled.
struct Base {
    /// The session, with the types the base made.
    session: Session,
    mir: Mir,
    kept: Kept,
    shaders: Vec<(FuncId, Shader)>,
    code: som_codegen::Base,
    objects: Vec<PathBuf>,
}

/// Why a program wasn't built.
pub enum NotBuilt {
    Failed(Failed),
    Build(BuildError),
}

impl From<BuildError> for NotBuilt {
    fn from(e: BuildError) -> NotBuilt {
        NotBuilt::Build(e)
    }
}

impl Incremental {
    pub fn new(path: &Path, options: Options) -> Incremental {
        Incremental { path: path.to_path_buf(), options, packages: None, went_on: false }
    }

    /// Whether the last build went on from the packages as an earlier one compiled them.
    pub fn went_on(&self) -> bool {
        self.went_on
    }

    /// Builds the program as its files are now to `output`: as checked, and its executable.
    pub fn build(&mut self, output: &Path, options: &BuildOptions) -> Result<(Checked, PathBuf), NotBuilt> {
        let same = time_in(None, "packages", || self.packages.as_ref().is_some_and(|p| p.files.unchanged(&self.path, &self.options)));
        self.went_on = false;
        if !same {
            self.packages = self.read();
        }
        // No standard library to be found, or it has errors: checked with the program, which says so.
        let Some(packages) = &mut self.packages else {
            let checked = crate::check(&self.path, &self.options).map_err(NotBuilt::Failed)?;
            let exe = crate::build(&checked, output, options)?;
            return Ok((checked, exe));
        };
        if let Some(base) = &packages.base
            && let Some(built) = base.build(&self.path, &self.options, output, options)?
        {
            self.went_on = true;
            return Ok(built);
        }
        // Whole, to find what it reaches, and then that on its own for the builds after this one.
        let (checked, roots) = whole(&self.path, &self.options, &packages.session).map_err(NotBuilt::Failed)?;
        let exe = crate::build(&checked, output, options)?;
        packages.base = Base::of(&roots, &self.path, &self.options, &packages.session, output, options)?;
        Ok((checked, exe))
    }

    /// Every file of the program and its packages, as it is now: what a change to asks for it to be
    /// built again.
    pub fn look(&self) -> Look {
        let mut folders = vec![load::program_folder(&self.path)];
        folders.extend(self.packages.iter().flat_map(|p| p.files.folders.iter().cloned()));
        Look { files: looked_at(&folders, &self.path), folders }
    }

    /// [`Incremental::look`] at the program's own files alone, which is quick enough to do often.
    pub fn look_near(&self) -> Look {
        let folders = vec![load::program_folder(&self.path)];
        Look { files: looked_at(&folders, &self.path), folders }
    }

    fn read(&self) -> Option<Packages> {
        // Looked at before they're read: a file changed since is seen as changed next time.
        let chain = Chain::of(&self.path, &self.options)?;
        let mut files = Files::of(chain.folders(), &self.path, &self.options);
        let session = chain.saved_or_check(&self.options)?;
        files.opened = session.opened.clone();
        Some(Packages { files, session, base: None })
    }
}

/// The program at `path`, checked whole after `session`, and what it asked of its packages.
fn whole(path: &Path, options: &Options, session: &Session) -> Result<(Checked, Roots), Failed> {
    let mut passes = Passes::new(options, OnError::Stop);
    passes.library = Some(session);
    passes.part = Some(Part::Whole);
    let checked = checked(path, options, session, &mut passes)?;
    let mut roots = passes.apart.take().expect("lowered in parts").roots;
    roots.note_run(&checked.mir);
    Ok((checked, roots))
}

fn checked(path: &Path, options: &Options, session: &Session, passes: &mut Passes) -> Result<Checked, Failed> {
    let (ast, errors) = crate::load_on_session(session, path, &options.toolchain);
    if !errors.is_empty() {
        return Err(Failed { errors: errors.into_iter().map(Error::Load).collect(), warnings: Vec::new() });
    }
    match crate::check_passes(ast, options, passes) {
        Ok(checked) => Ok(Checked { warnings: std::mem::take(&mut passes.warnings), ..checked }),
        Err(Stopped) => Err(Failed {
            errors: std::mem::take(&mut passes.errors),
            warnings: std::mem::take(&mut passes.warnings),
        }),
    }
}

impl Base {
    /// The base of the program at `path`: what `roots` ask for of `session`, compiled. `None` if
    /// anything's wrong in it, which building the program whole says.
    fn of(
        roots: &Roots,
        path: &Path,
        options: &Options,
        session: &Session,
        output: &Path,
        build: &BuildOptions,
    ) -> Result<Option<Base>, BuildError> {
        let named = Some("base");
        let root = load::program_folder(path);
        let ast = load::nothing_on(&session.ast, &root, &options.toolchain);
        let mut passes = Passes::new(options, OnError::Stop);
        passes.library = Some(session);
        let Ok(mut front) = passes.front(ast) else {
            return Ok(None);
        };
        front.ast.strict = options.strict;
        let pointer_bytes = options.toolchain.target.pointer_bytes();
        let part = How::Part(Part::Base(roots));
        let lowered = time_in(named, "lower", || {
            pipeline::lower_rounds(&front.ast, &front.names, &mut front.typed, pointer_bytes, &session.lowered, part)
        });
        let Ok(pipeline::Lowered { mut mir, apart: Some(apart), .. }) = lowered else {
            return Ok(None);
        };
        mir.pointer_bytes = pointer_bytes;
        let borrows = time_in(named, "borrowcheck", || {
            pipeline::borrow_errors(&front.ast, &mir, Vec::new())
        });
        if !borrows.is_empty() || !time_in(named, "comptime", || som_comptime::run(&mut mir)).is_empty() {
            return Ok(None);
        }
        let Ok(shaders) = time_in(named, "shaders", || passes.shaders(&mut mir)) else {
            return Ok(None);
        };
        let shaders = std::mem::take(&mut passes.entries).into_iter().zip(shaders).collect();
        let optimized = time_in(named, "optimize", || som_optimize::optimized_base(&mut mir, &apart.run));
        let (made, code) = time_in(named, "emit", || som_codegen::emit_base(&optimized, BASE_UNITS));
        let objects = units::objects(&made, &options.toolchain, output, build)?;
        let mut session = session.clone();
        *session.typeck.table_mut() = mir.types.unerased();
        Ok(Some(Base { session, mir, kept: apart.kept, shaders, code, objects }))
    }

    /// The program at `path` built after it. `None` if it can't be gone on from.
    fn build(
        &self,
        path: &Path,
        options: &Options,
        output: &Path,
        build: &BuildOptions,
    ) -> Result<Option<(Checked, PathBuf)>, NotBuilt> {
        let mut passes = Passes::new(options, OnError::Stop);
        passes.library = Some(&self.session);
        passes.part = Some(Part::After(som_lower::Base { kept: &self.kept, mir: &self.mir }));
        passes.shaded = &self.shaders;
        let checked = checked(path, options, &self.session, &mut passes);
        if passes.apart.as_ref().is_some_and(|apart| apart.stale) {
            return Ok(None);
        }
        let checked = checked.map_err(NotBuilt::Failed)?;
        let emitted = time_in(Some("C"), "emit", || som_codegen::emit_c_after(&checked.mir, &self.code, UNITS))
            .map_err(|e| crate::build::codegen_error(&checked, e))?;
        let som_codegen::Emitted::Units(made) = emitted else {
            return Ok(None);
        };
        // Someone cleared the build folder.
        if !self.objects.iter().all(|object| object.exists()) {
            return Ok(None);
        }
        let mut objects = units::objects(&made, &options.toolchain, output, build)?;
        objects.extend(self.objects.iter().cloned());
        let exe = units::link(&checked, &objects, output, build)?;
        Ok(Some((checked, exe)))
    }
}

/// The files of a program, as they were when looked at.
#[derive(PartialEq, Eq)]
pub struct Look {
    folders: Vec<PathBuf>,
    files: Vec<Looked>,
}

impl Look {
    /// Notes that what was `earlier` is `now`, a part of what it looked at.
    pub fn replace(&mut self, earlier: &Look, now: &Look) {
        self.files.retain(|file| earlier.files.binary_search(file).is_err());
        self.files.extend(now.files.iter().cloned());
        self.files.sort();
    }

    /// Whether it differs from `earlier` only by looking in more folders.
    pub fn only_more_than(&self, earlier: &Look) -> bool {
        self.folders != earlier.folders && earlier.files.iter().all(|file| self.files.binary_search(file).is_ok())
    }

    /// Whether anything but som code differs from `earlier`: C code or a package file, which
    /// the packages' own builds may be of.
    pub fn beyond_som(&self, earlier: &Look) -> bool {
        let other = |look: &Look| -> Vec<Looked> {
            (look.files.iter())
                .filter(|(path, ..)| {
                    path.extension().is_none_or(|e| e != "som")
                        || path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('@'))
                })
                .cloned()
                .collect()
        };
        other(self) != other(earlier)
    }
}

/// A file, its size and when it was last changed.
type Looked = (PathBuf, u64, Option<SystemTime>);

/// What a program's packages were made of, as it was: each file by its size and time, and which
/// packages they are.
struct Files {
    folders: Vec<PathBuf>,
    files: Vec<Looked>,
    /// The packages the program names, and where each is.
    used: Vec<(String, PathBuf)>,
    opened: Vec<Opened>,
}

impl Files {
    fn of(folders: Vec<PathBuf>, path: &Path, options: &Options) -> Files {
        Files {
            files: looked_at(&folders, path),
            folders,
            used: load::packages_used(path, &options.toolchain, &options.overlay),
            opened: Vec::new(),
        }
    }

    fn unchanged(&self, path: &Path, options: &Options) -> bool {
        self.files == looked_at(&self.folders, path)
            && self.used == load::packages_used(path, &options.toolchain, &options.overlay)
            && self.opened.iter().all(Opened::unchanged)
    }
}

/// Every file in `folders`, and what says which packages the program at `path` has.
fn looked_at(folders: &[PathBuf], path: &Path) -> Vec<Looked> {
    let mut files = Vec::new();
    for folder in folders {
        collect_files(folder, &|_| true, &mut files);
        files.push(folder.join(crate::toolchain::BUILD_DIR).join(crate::extern_code::EXTERN_DIR));
    }
    let root = load::program_folder(path);
    files.extend([som_lang::PACKAGE_FILE, som_lang::LOCK_FILE].map(|name| root.join(name)));
    files.extend(crate::package::local_file(&root));
    files.sort();
    files.dedup();
    (files.into_iter())
        .map(|file| {
            let meta = std::fs::metadata(&file).ok();
            let (len, time) = meta.map_or((0, None), |m| (m.len(), m.modified().ok()));
            (file, len, time)
        })
        .collect()
}
