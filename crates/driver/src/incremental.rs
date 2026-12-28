//! A program built again after an edit, doing only what the edit asks for.
//!
//! What its packages are is kept: the [`Session`] they're checked in, and the *base*, all the
//! program reaches of them, lowered, checked, optimized and compiled once (see `som_lower::base`).
//! After an edit to the program its own files are loaded and checked as in any build, by the
//! same passes with nothing left out, and only its own functions are lowered, checked and
//! compiled, and linked with the base's objects. A change to a package, or to anything else the
//! base was made of, makes it again.
//!
//! It's kept in a file beside the program for the next `som build` ([`crate::snapshot`]), and in
//! memory by a process that builds more than once.

use crate::build::BuildError;
use crate::pipeline::{self, How, OnError, Passes, Stopped};
use crate::session::{Chain, Opened, collect_files, made_files};
use crate::timings::time_in;
use crate::{BuildOptions, Checked, Error, Failed, Options, Session, Shader, load, snapshot, toolchain, units};
use som_base::parallel::{beside, joined};
use som_lower::{Kept, Part, Roots};
use som_mir::{FuncId, Mir};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::SystemTime;

/// How many C files the base is cut into, and the program's own functions.
const BASE_UNITS: usize = 256;
const UNITS: usize = 64;

/// A program that's built again as it's edited.
pub struct Incremental {
    path: PathBuf,
    options: Options,
    packages: Option<Packages>,
    went_on: bool,
    /// What [`Incremental::start`] started reading.
    reading: Option<Reading>,
}

/// A snapshot being read: with which key, and what comes of it.
type Reading = (String, JoinHandle<Option<(Files, Base)>>);

/// What's kept of a program's packages.
struct Packages {
    /// Every file they're made of, as it was when they were read.
    files: Files,
    /// Not of those read from a file, which have the base's.
    session: Option<Session>,
    base: Option<Base>,
}

/// All a program reaches of its packages, compiled.
pub(crate) struct Base {
    /// The session, with the types the base made.
    pub(crate) session: Session,
    pub(crate) mir: Mir,
    pub(crate) kept: Kept,
    pub(crate) shaders: Vec<(FuncId, Shader)>,
    /// What its generic functions have the compiler say, each for the types it was made with.
    pub(crate) said: Vec<som_comptime::Said>,
    /// Not of one that's only checked after ([`Incremental::check`]).
    pub(crate) compiled: Option<Compiled>,
}

/// A base as the C compiler was given it.
pub(crate) struct Compiled {
    pub(crate) code: som_codegen::Base,
    pub(crate) objects: Vec<PathBuf>,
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
        Incremental { path: path.to_path_buf(), options, packages: None, went_on: false, reading: None }
    }

    /// Whether the last build went on from the packages as an earlier one compiled them.
    pub fn went_on(&self) -> bool {
        self.went_on
    }

    /// Whether the program at `path` is worth building this way: one with packages, which take far
    /// longer than it does, built as it's worked on. With more than `-O1` it's built whole, for
    /// the C compiler to optimize across all of it.
    pub fn suits(path: &Path, options: &Options, build: &BuildOptions) -> bool {
        let toolchain = &options.toolchain;
        let worked_on = matches!(build.opt_level, toolchain::OptLevel::O0 | toolchain::OptLevel::O1);
        let kept = !options.no_cache && options.overlay.is_empty() && !options.no_optimize;
        let whole = options.test || options.every_system || toolchain.profiling || toolchain.stack || units::chosen();
        worked_on
            && kept
            && !whole
            && toolchain.target.os() != toolchain::Os::Web
            && !load::packages_used(path, toolchain, &options.overlay).is_empty()
    }

    /// Starts on what [`Incremental::build`] with the same `output` and `options` needs whatever the
    /// program is: for whoever has something else to do before it.
    pub fn start(&mut self, output: &Path, options: &BuildOptions) {
        let toolchain = self.options.toolchain.clone();
        std::thread::spawn(move || units::compiler_identity(&toolchain));
        if self.options.no_cache {
            return;
        }
        let (saved, own) = (snapshot::path(output), self.options.clone());
        let key = snapshot::key(&self.path, &self.options, options);
        let with = key.clone();
        let read = move || time_in(Some("base"), "read", || snapshot::read(&saved, &with, &own));
        self.reading = Some((key, std::thread::spawn(read)));
    }

    /// Builds the program as its files are now to `output`: as checked, and its executable.
    pub fn build(&mut self, output: &Path, options: &BuildOptions) -> Result<(Checked, PathBuf), NotBuilt> {
        self.went_on = false;
        let (path, own) = (self.path.clone(), self.options.clone());
        let unchanged = |files: &Files| files.unchanged(&path, &own);
        let same = time_in(None, "packages", || self.packages.as_ref().is_some_and(|p| unchanged(&p.files)));
        if !same {
            self.packages = None;
        }
        let saved = snapshot::path(output);
        let key = snapshot::key(&self.path, &self.options, options);
        if self.packages.is_none() {
            if self.reading.is_none() {
                self.start(output, options);
            }
            let read = self.reading.take().filter(|(with, _)| *with == key);
            let read = read.and_then(|(_, reading)| reading.join().ok().flatten());
            // Looked at once it's read: whatever changed in the meantime is seen.
            self.packages = (read.filter(|(files, _)| unchanged(files)))
                .map(|(files, base)| Packages { files, session: None, base: Some(base) });
        }
        if let Some(Packages { base: Some(base), .. }) = &self.packages
            && let Some(built) = base.build(&self.path, &self.options, output, options)?
        {
            self.went_on = true;
            return Ok(built);
        }
        if self.packages.as_ref().is_none_or(|p| p.session.is_none()) {
            self.packages = self.read();
        }
        // No standard library to be found, or it has errors: checked with the program, which says so.
        let Some(Packages { files, session: Some(session), base }) = &mut self.packages else {
            let checked = crate::check(&self.path, &self.options).map_err(NotBuilt::Failed)?;
            let exe = crate::build(&checked, output, options)?;
            return Ok((checked, exe));
        };
        *base = None;
        let (begun, made) = std::thread::scope(|scope| {
            let session = &*session;
            let begun = beside(scope, || time_in(Some("packages"), "save", || snapshot::begin(session)));
            let made = asked(&self.path, &self.options, session)
                .map(|roots| Base::of(&roots, &self.path, &self.options, session, Some((output, options))));
            (joined(begun), made)
        });
        if let Some(made) = made.transpose()?.flatten() {
            // Kept while the program is built after it, and if that has errors too: it's the packages' alone.
            let built = std::thread::scope(|scope| {
                // In a folder that can't be written to it's made again next time.
                beside(scope, || {
                    let _ = time_in(Some("base"), "save", || snapshot::write(&saved, &key, files, begun, &made));
                });
                made.build(&self.path, &self.options, output, options)
            });
            match built {
                Ok(None) => {
                    let _ = std::fs::remove_file(&saved);
                }
                built => {
                    *base = Some(made);
                    return built.map(|built| built.expect("gone on from"));
                }
            }
        }
        let checked = whole(&self.path, &self.options, session).map_err(NotBuilt::Failed)?;
        let exe = crate::build(&checked, output, options)?;
        Ok((checked, exe))
    }

    /// Checks the program as its files are now, all of it, without building it: gone on from what
    /// [`Incremental::build`] kept. With [`Options::hot`], its shaders are its packages' too, each by
    /// the name it has in what was built.
    pub fn check(&mut self) -> Result<Checked, Failed> {
        let same = self.packages.as_ref().is_some_and(|p| p.files.unchanged(&self.path, &self.options));
        if let Some(Packages { base: Some(base), .. }) = self.packages.as_ref().filter(|_| same)
            && let Some(checked) = base.check(&self.path, &self.options)?
        {
            return Ok(checked);
        }
        if !same || self.packages.as_ref().is_none_or(|p| p.session.is_none()) {
            self.packages = self.read();
        }
        let Some(Packages { session: Some(session), base, .. }) = &mut self.packages else {
            return crate::check(&self.path, &self.options);
        };
        *base = None;
        if let Some(roots) = asked(&self.path, &self.options, session)
            && let Ok(Some(made)) = Base::of(&roots, &self.path, &self.options, session, None)
        {
            let checked = made.check(&self.path, &self.options);
            if !matches!(checked, Ok(None)) {
                *base = Some(made);
                return checked.map(|checked| checked.expect("gone on from"));
            }
        }
        whole(&self.path, &self.options, session)
    }

    /// Every file of the program and its packages, as it is now: what a change to asks for it to be
    /// built again.
    pub fn look(&self) -> Look {
        let mut folders = vec![load::program_folder(&self.path)];
        folders.extend(self.packages.iter().flat_map(|p| p.files.folders.iter().cloned()));
        Look { files: looked_at(&folders, &self.path, &self.options), folders }
    }

    /// [`Incremental::look`] at the program's own files alone, which is quick enough to do often.
    pub fn look_near(&self) -> Look {
        let folders = vec![load::program_folder(&self.path)];
        Look { files: looked_at(&folders, &self.path, &self.options), folders }
    }

    fn read(&self) -> Option<Packages> {
        // Looked at before they're read: a file changed since is seen as changed next time.
        let chain = Chain::of(&self.path, &self.options)?;
        let mut files = Files::of(chain.folders(), &self.path, &self.options);
        let session = chain.saved_or_check(&self.options)?;
        files.opened = session.opened.clone();
        Some(Packages { files, session: Some(session), base: None })
    }
}

/// The program at `path`, checked whole after `session`: for what's wrong with it, or where it can't go on from
/// a base.
fn whole(path: &Path, options: &Options, session: &Session) -> Result<Checked, Failed> {
    let mut passes = Passes::new(options, OnError::Stop);
    passes.library = Some(session);
    checked(path, options, session, &mut passes)
}

/// What the program at `path` asks of its packages, `session`, found from its own functions alone. `None`
/// if anything's wrong with it, which checking it whole says.
fn asked(path: &Path, options: &Options, session: &Session) -> Option<Roots> {
    let (ast, errors) = crate::load_on_session(session, path, &options.toolchain);
    if !errors.is_empty() {
        return None;
    }
    let mut passes = Passes::new(options, OnError::Stop);
    passes.library = Some(session);
    let mut front = passes.front(ast).ok()?;
    front.ast.strict = options.strict;
    let proven = som_prove::prove_all(&front.ast, &front.names, &front.typed, false);
    if !passes.errors.is_empty() || !proven.errors.is_empty() {
        return None;
    }
    front.typed.mark_unproven(proven.unproven);
    let pointer_bytes = options.toolchain.target.pointer_bytes();
    let part = How::Part(Part::Scout);
    let lowered =
        pipeline::lower_rounds(&front.ast, &front.names, &mut front.typed, pointer_bytes, &session.lowered, part);
    let pipeline::Lowered { mir, apart: Some(apart), .. } = lowered.ok()? else {
        return None;
    };
    let mut roots = apart.roots;
    let run = som_optimize::shake::run(&mir)?;
    roots.note_run(|id| run.contains(&id));
    Some(roots)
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
        build: Option<(&Path, &BuildOptions)>,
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
        if !borrows.is_empty() || !som_borrowcheck::split_coroutines(&mut mir).is_empty() {
            return Ok(None);
        }
        let ran = time_in(named, "comptime", || som_comptime::run(&mut mir, &|_| false));
        if !ran.errors.is_empty() {
            return Ok(None);
        }
        // The C is of the functions as they're optimized, and the shaders of them as they were lowered.
        let (made, optimized) = std::thread::scope(|scope| {
            let mir = &mir;
            let optimized = build.map(|_| beside(scope, || time_in(named, "optimize", || som_optimize::optimized_base(mir))));
            let made = time_in(named, "shaders", || pipeline::ShadersMade::of(mir));
            (made, optimized.map(joined))
        });
        let Ok(shaders) = passes.shaders_made(&mut mir, made) else {
            return Ok(None);
        };
        let shaders = std::mem::take(&mut passes.entries).into_iter().zip(shaders).collect();
        let compiled = match build.zip(optimized) {
            None => None,
            Some(((output, build), mut optimized)) => {
                som_optimize::compile_base(&mut mir, &mut optimized, &apart.run);
                let (made, code) = time_in(named, "emit", || som_codegen::emit_base(&optimized, BASE_UNITS));
                let objects = units::objects(&made, &options.toolchain, output, build)?;
                Some(Compiled { code, objects })
            }
        };
        let mut session = session.clone();
        *session.typeck.table_mut() = mir.types.unerased();
        Ok(Some(Base { session, mir, kept: apart.kept, shaders, said: ran.said, compiled }))
    }

    /// The program at `path` checked after it. `None` if it can't be gone on from.
    fn check(&self, path: &Path, options: &Options) -> Result<Option<Checked>, Failed> {
        let mut passes = Passes::new(options, OnError::Stop);
        passes.library = Some(&self.session);
        passes.part = Some(Part::After(som_lower::Base { kept: &self.kept, mir: &self.mir }));
        passes.shaded = &self.shaders;
        passes.said = &self.said;
        let checked = checked(path, options, &self.session, &mut passes);
        if passes.apart.as_ref().is_some_and(|apart| apart.stale) {
            return Ok(None);
        }
        let mut checked = checked?;
        // Swapped as the program's own are.
        if options.hot {
            checked.shaders.extend(self.shaders.iter().map(|(_, shader)| shader.clone()));
        }
        Ok(Some(checked))
    }

    /// The program at `path` built after it. `None` if it can't be gone on from.
    fn build(
        &self,
        path: &Path,
        options: &Options,
        output: &Path,
        build: &BuildOptions,
    ) -> Result<Option<(Checked, PathBuf)>, NotBuilt> {
        let Some(compiled) = &self.compiled else {
            return Ok(None);
        };
        let Some(checked) = self.check(path, options).map_err(NotBuilt::Failed)? else {
            return Ok(None);
        };
        let emitted = time_in(Some("C"), "emit", || som_codegen::emit_c_after(&checked.mir, &compiled.code, UNITS))
            .map_err(|e| crate::build::codegen_error(&checked, e))?;
        let som_codegen::Emitted::Units(made) = emitted else {
            return Ok(None);
        };
        // Someone cleared the build folder.
        if !compiled.objects.iter().all(|object| object.exists()) {
            return Ok(None);
        }
        let mut objects = units::objects(&made, &options.toolchain, output, build)?;
        compiled.objects.iter().for_each(|object| units::used(object));
        objects.extend(compiled.objects.iter().cloned());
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
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub(crate) struct Files {
    folders: Vec<PathBuf>,
    files: Vec<Looked>,
    /// The packages the program names, and where each is.
    used: Vec<(String, PathBuf)>,
    pub(crate) opened: Vec<Opened>,
}

impl Files {
    fn of(folders: Vec<PathBuf>, path: &Path, options: &Options) -> Files {
        Files {
            files: looked_at(&folders, path, options),
            folders,
            used: load::packages_used(path, &options.toolchain, &options.overlay),
            opened: Vec::new(),
        }
    }

    fn unchanged(&self, path: &Path, options: &Options) -> bool {
        self.files == looked_at(&self.folders, path, options)
            && self.used == load::packages_used(path, &options.toolchain, &options.overlay)
            && self.opened.iter().all(Opened::unchanged)
    }
}

/// Every file in `folders`, and what says which packages the program at `path` has.
fn looked_at(folders: &[PathBuf], path: &Path, options: &Options) -> Vec<Looked> {
    let mut files = Vec::new();
    for folder in folders {
        collect_files(folder, &|_| true, &mut files);
        files.extend(made_files(folder, &options.toolchain.target));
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
