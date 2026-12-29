//! The standard library, checked once for a system and kept: in memory for the corpus,
//! which checks many programs, and in `std/.build/[<triple>/]std.sompkg` for `som` itself,
//! which would otherwise check it again for every program.
//!
//! A package a program uses (`use wgpu`) is a unit of its own too. It's checked after the
//! standard library and the packages it uses, and nothing else, and only its own part is
//! kept, in the program's `.build/[<triple>/]<package>.sompkg`: what it is depends on its
//! files and those units alone, so it's checked again only when they change. What a program
//! is checked after is a session of units, each taken in from its part in turn
//! ([`som_base::units`]), wherever the session numbers it. Packages can't use each other in
//! a circle: a unit is checked after the units it uses.

use som_ast::{Ast, UnitId};
use som_base::parallel::{beside, joined};
use som_base::renumbering::{self, Renumbering};
use som_base::sources;
use som_base::units::Units;
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use crate::{Error, Failed, Options, load, pipeline, stdlib, targets, timings, toolchain};

/// Changed whenever what's written changes in a way the compiler's own stamp wouldn't show.
const FORMAT: u32 = 6;

/// The standard library, and packages after it, loaded and checked for a system: a session
/// of units, for programs checked after them ([`crate::check_on`]) without checking them
/// again.
#[derive(Clone)]
pub struct Session {
    pub(crate) ast: Ast,
    pub(crate) resolved: som_resolve::Resolved,
    pub(crate) typeck: som_typeck::Base,
    pub(crate) toolchain: toolchain::Toolchain,
    /// Its units' names, by number: the standard library's first.
    units: Vec<String>,
    /// How many types the standard library has: what every session's types begin with.
    std_types: usize,
    /// What each library's check lowered, saved with it: what a program reaches of them is taken
    /// as it is, not lowered again (see `som_lower`'s `cache`). The standard library's isn't.
    pub(crate) lowered: Vec<Arc<som_lower::Saved>>,
    /// What compile-time code of its packages opened, as it was: a package that opened one that
    /// changed since is checked again, and so are those that use it.
    pub(crate) opened: Vec<Opened>,
}

/// The sessions [`Session::shared`] keeps.
static SHARED: Mutex<Vec<Shared>> = Mutex::new(Vec::new());

/// A session in memory, with what it was made of, and the programs that were last checked after
/// it: it's kept as long as there are any.
struct Shared {
    stamp: String,
    session: Arc<Session>,
    programs: HashSet<PathBuf>,
}

/// What's written of the standard library's [`Session`]: all but what's made again for the
/// system.
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    ast: Ast,
    resolved: som_resolve::Resolved,
    typeck: som_typeck::Base,
}

/// [`Saved`], borrowed, for writing.
#[derive(serde::Serialize)]
struct SavedRef<'a> {
    ast: &'a Ast,
    resolved: &'a som_resolve::Resolved,
    typeck: &'a som_typeck::Base,
}

/// A unit's part of a session, which is written after its [`Front`].
struct Part {
    ast: Ast,
    resolved: som_resolve::Resolved,
    typeck: som_typeck::Base,
}

/// What's before a unit's part: the session's types, which its types are ids of, then its syntax
/// tree, names and types, and what its check lowered. Each is read apart.
#[derive(serde::Serialize, serde::Deserialize)]
struct Front {
    opened: Vec<Opened>,
    sources: Vec<sources::Written>,
    /// The session's units' names, which it numbers units by: its own the last.
    units: Vec<String>,
    /// How many bytes each of them has.
    sizes: [u64; 5],
}

/// What `piece` of a part is, its spans of `sources` and its ids as `renumbering` says.
fn read_piece<T: serde::de::DeserializeOwned>(
    piece: &[u8],
    sources: &sources::Sources,
    renumbering: &Arc<Renumbering>,
) -> Option<T> {
    use bincode::Options as _;
    sources::reading_from(sources, || {
        renumbering::reading_shared(renumbering, || bincode::DefaultOptions::new().deserialize(piece)).ok()
    })
}

/// A library, by its name and folder: `wgpu`, `../wgpu`.
type Unit = (String, PathBuf);

impl Session {
    /// One of what an earlier one had, read from a file: `units` are its units' names and how many
    /// types the standard library has.
    pub(crate) fn of(
        ast: Ast,
        resolved: som_resolve::Resolved,
        typeck: som_typeck::Base,
        toolchain: toolchain::Toolchain,
        (units, std_types): (Vec<String>, usize),
        lowered: Vec<Arc<som_lower::Saved>>,
        opened: Vec<Opened>,
    ) -> Session {
        Session { ast, resolved, typeck, toolchain, units, std_types, lowered, opened }
    }

    pub(crate) fn units(&self) -> &[String] {
        &self.units
    }

    pub(crate) fn std_types(&self) -> usize {
        self.std_types
    }

    /// The standard library for `options`' system, checked now.
    pub fn check(options: &Options) -> Result<Session, Failed> {
        let (ast, errors) =
            timings::time_in(Some("std"), "parse", || load::load_std(&options.toolchain));
        if !errors.is_empty() {
            return Err(failed(errors.into_iter().map(Error::Load).collect()));
        }
        let (resolved, errors) =
            timings::time_in(Some("std"), "resolve", || som_resolve::resolve_unit(&ast));
        if !errors.is_empty() {
            return Err(failed(errors.into_iter().map(Error::Resolve).collect()));
        }
        let pointer_bytes = options.toolchain.target.pointer_bytes();
        let (typed, errors, typeck) = timings::time_in(Some("std"), "typecheck", || {
            pipeline::typecheck_unit_rounds(
                &ast,
                &resolved.names,
                pointer_bytes,
                pipeline::Rounds::Keep,
            )
        });
        if !errors.is_empty() {
            return Err(failed(errors));
        }
        let mut typeck = typeck.expect("kept");
        // Which of its `+`s need no check, for the programs it's lowered into. What else
        // proving finds is said when it's checked on its own.
        let proven = timings::time_in(Some("std"), "prove", || {
            som_prove::prove_all(&ast, &resolved.names, &typed, false)
        });
        typeck.mark_fits(proven.fits);
        typeck.mark_unproven(proven.unproven);
        Ok(Session {
            std_types: typeck.table().count(),
            ast,
            resolved,
            typeck,
            toolchain: options.toolchain.clone(),
            units: vec![som_ast::STD_UNIT.to_string()],
            lowered: Vec::new(),
            opened: Vec::new(),
        })
    }

    /// These units, and library `name` in `folder` checked now after them, for the program in
    /// `root`: the last unit.
    fn then(
        &self,
        (name, folder): &Unit,
        root: &Path,
        options: &Options,
    ) -> Result<Session, Failed> {
        let toolchain = &options.toolchain;
        let before = som_comptime::times_opened();
        let (ast, errors) = timings::time_in(Some(name), "parse", || {
            crate::loops::written_out(Some(self), toolchain, |elements| {
                load::load_unit_on(&self.ast, name, folder, root, toolchain, elements)
            })
        });
        if !errors.is_empty() {
            return Err(failed(errors.into_iter().map(Error::Load).collect()));
        }
        let (resolved, errors) = timings::time_in(Some(name), "resolve", || {
            som_resolve::resolve_unit_after(&ast, &self.resolved)
        });
        if !errors.is_empty() {
            return Err(failed(errors.into_iter().map(Error::Resolve).collect()));
        }
        let pointer_bytes = toolchain.target.pointer_bytes();
        let rounds = pipeline::Rounds::KeepAfter(&self.typeck);
        let (mut typed, errors, typeck) = timings::time_in(Some(name), "typecheck", || {
            pipeline::typecheck_unit_rounds(&ast, &resolved.names, pointer_bytes, rounds)
        });
        if !errors.is_empty() {
            return Err(failed(errors));
        }
        // Its own functions' bodies, once, here: not in every program that uses it.
        let lowered = timings::time_in(Some(name), "functions", || {
            pipeline::check_bodies(
                &ast,
                &resolved.names,
                &mut typed,
                pointer_bytes,
                &self.lowered,
            )
        });
        let lowered = lowered.map_err(failed)?;
        let mut units = self.units.clone();
        units.push(name.clone());
        let mut typeck = typeck.expect("kept");
        typeck.mark_fits(typed.all_fits());
        typeck.mark_unproven(typed.unproven().clone());
        let mut all = self.lowered.clone();
        all.push(Arc::new(lowered));
        let mut opened = self.opened.clone();
        // By anything checked at once with it too, which can only have it checked again needlessly.
        opened.extend(som_comptime::opened_since(before).into_iter().map(Opened::now));
        Ok(Session {
            ast,
            resolved,
            typeck,
            toolchain: toolchain.clone(),
            units,
            std_types: self.std_types,
            lowered: all,
            opened,
        })
    }

    /// The last unit's part, written: what [`Session::take_in`] reads.
    fn part(&self) -> Vec<u8> {
        use bincode::Options as _;
        let codec = bincode::DefaultOptions::new();
        let unit = self.ast.unit;
        let part = Part {
            ast: self.ast.part(unit),
            resolved: self.resolved.part(unit),
            typeck: self.typeck.part(unit),
        };
        let empty = som_lower::Saved::default();
        let lowered = self.lowered.last().map_or(&empty, |l| &**l);
        let (pieces, table) = sources::writing(|| {
            Ok::<_, bincode::Error>([
                codec.serialize(self.typeck.table())?,
                codec.serialize(&part.ast)?,
                codec.serialize(&part.resolved)?,
                codec.serialize(&part.typeck)?,
                codec.serialize(lowered)?,
            ])
        });
        let pieces = pieces.expect("a unit's part is written");
        let sizes = pieces.each_ref().map(|piece| piece.len() as u64);
        let mut bytes = codec
            .serialize(&Front { opened: self.opened.clone(), sources: table, units: self.units.clone(), sizes })
            .expect("what's before a unit's part is written");
        for piece in pieces {
            bytes.extend(piece);
        }
        bytes
    }

    /// Takes in a unit's part, as [`Session::part`] wrote it, numbering it after these units.
    /// `None` if it can't be read, or names a unit this session doesn't have.
    fn take_in(&mut self, bytes: &[u8]) -> Option<()> {
        use bincode::Options as _;
        let codec = bincode::DefaultOptions::new();
        let mut rest = bytes;
        let front: Front = codec.deserialize_from(&mut rest).ok()?;
        for file in front.opened {
            if !self.opened.contains(&file) {
                self.opened.push(file);
            }
        }
        let [types, ast, resolved, typeck, lowered] = front.sizes.map(|size| {
            let (piece, after) = rest.split_at_checked(size as usize)?;
            rest = after;
            Some(piece)
        });
        let sources = sources::made(front.sources);
        let (own, uses) = front.units.split_last()?;
        // Each unit it names as this session numbers it, and its own after them.
        let unit = self.units.len() as UnitId;
        let mut units = Renumbering::default();
        for (number, name) in uses.iter().enumerate() {
            let here = self.units.iter().position(|u| u == name)?;
            units.units.insert(number as UnitId, here as UnitId);
        }
        units.units.insert(uses.len() as UnitId, unit);
        let mut all = Renumbering { units: units.units.clone(), ..Renumbering::default() };
        let units = Arc::new(units);
        let types: som_typeck::TypeTable = read_piece(types?, &sources, &units)?;
        all.ids_of(self.typeck.table_mut().take_in(&types, self.std_types));
        let all = Arc::new(all);
        let (ast, resolved, typeck, lowered) = std::thread::scope(|scope| {
            let ast = beside(scope, || read_piece::<Ast>(ast?, &sources, &all));
            let resolved = beside(scope, || read_piece::<som_resolve::Resolved>(resolved?, &sources, &all));
            // Its types are its own table's, not the session's: only its units are renumbered.
            let lowered = beside(scope, || read_piece::<som_lower::Saved>(lowered?, &sources, &units));
            let typeck = typeck.and_then(|piece| read_piece::<som_typeck::Base>(piece, &sources, &all));
            (joined(ast), joined(resolved), typeck, joined(lowered))
        });
        let (ast, resolved, typeck, lowered) = (ast?, resolved?, typeck?, lowered?);
        self.lowered.push(Arc::new(lowered));
        self.ast.absorb(ast);
        self.resolved.absorb(resolved);
        self.typeck.absorb(typeck);
        self.ast.unit = unit;
        self.resolved.continue_at(unit + 1);
        self.typeck.continue_at(unit + 1);
        self.units.push(own.clone());
        Some(())
    }

    /// What the program at `path` is checked after, kept in memory for whatever else this
    /// process checks (an editor's), as long as their files and the compiler stay as they are:
    /// read or checked again when they don't. `None` if the standard library can't be found,
    /// or has errors. One no program is checked after any more is let go of: each has hundreds of
    /// megabytes.
    pub fn shared(path: &Path, options: &Options) -> Option<Arc<Session>> {
        let chain = Chain::of(path, options)?;
        let stamp = chain.stamp(options);
        let mut shared = SHARED.lock().ok()?;
        // It may have been checked after others until now, before it used what it uses.
        let target = format!("{:?}", options.toolchain.target);
        let leave = |shared: &mut Vec<Shared>| {
            shared.retain_mut(|s| {
                let left = format!("{:?}", s.session.toolchain.target) == target && s.programs.remove(path);
                !(left && s.programs.is_empty())
            });
        };
        let current = |s: &Shared| s.stamp == stamp && s.session.opened.iter().all(Opened::unchanged);
        if let Some(at) = shared.iter().position(current) {
            let session = shared[at].session.clone();
            if !shared[at].programs.contains(path) {
                shared[at].programs.insert(path.to_path_buf());
                let kept = shared.swap_remove(at);
                leave(&mut shared);
                shared.push(kept);
            }
            return Some(session);
        }
        let library = Arc::new(chain.saved_or_check(options)?);
        leave(&mut shared);
        // One per system and libraries: an older one of the same is out of date.
        let same = |l: &Session| {
            format!("{:?}", l.toolchain.target) == target && l.units == library.units
        };
        let mut programs = HashSet::from([path.to_path_buf()]);
        for old in shared.extract_if(.., |s| same(&s.session)) {
            programs.extend(old.programs);
        }
        shared.push(Shared { stamp, session: library.clone(), programs });
        Some(library)
    }

    /// Lets go of what [`Session::shared`] keeps for the program at `path` alone, once it isn't
    /// checked any more.
    pub fn let_go(path: &Path) {
        let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
        shared.retain_mut(|s| !(s.programs.remove(path) && s.programs.is_empty()));
    }

    /// What the program at `path` is checked after: the standard library, and each library it
    /// uses after those that library uses, each as saved, if that was for this compiler and
    /// its files and units as they are now, or else checked now and saved. A library with
    /// errors, and those after it, are left for the program to load, which says what's wrong
    /// where it is. `None` if there's no standard library to be found, or it has errors.
    pub fn saved_or_check(path: &Path, options: &Options) -> Option<Session> {
        Chain::of(path, options)?.saved_or_check(options)
    }

    /// The standard library alone, as saved or checked now: what `@package.som` in `root` is
    /// checked after, as it can use nothing else.
    pub fn std_only(root: &Path, options: &Options) -> Option<Session> {
        let std = stdlib::root()?;
        let toolchain = &options.toolchain;
        let std_stamp = timings::time_in(Some("std"), "read", || stamp(std, toolchain));
        let std_path = toolchain::build_dir(std, &toolchain.target).join("std.sompkg");
        let chain = Chain {
            root: root.to_path_buf(),
            std: (std_path, std_stamp),
            libraries: Vec::new(),
        };
        chain.saved_or_check(options)
    }

    /// The library in `folder`, on its own: checked after the standard library and the
    /// libraries it uses, as saved or checked now, and saved in its own `.build` as
    /// `<name>.sompkg`, by the name its `@package.som` gives, or its folder's if it has none. `None` if there's no standard library to be found, or it has errors, for
    /// the library to be checked as a program instead, which says what's wrong.
    pub fn build(given: &Path, options: &Options) -> Option<Built> {
        let folder = given.canonicalize().unwrap_or_else(|_| given.to_path_buf());
        let name = crate::package::package_name(&folder, options);
        let chain = Chain::of(&folder, options)?;
        let used: Vec<String> = chain.libraries.iter().map(|l| l.stamp.clone()).collect();
        let used: Vec<&str> = used.iter().map(String::as_str).collect();
        let stamp = library_stamp(&chain.std.1, &used, &name, &folder, &options.toolchain.target);
        let root = chain.root.clone();
        let before = chain.saved_or_check(options)?;
        let unit = (name.clone(), folder.clone());
        let checked = match before.then(&unit, &root, options) {
            Ok(checked) => checked,
            Err(failed) => return Some(Built::Failed(failed)),
        };
        // Where it was asked for, as it was named: shown so.
        let path =
            toolchain::build_dir(given, &options.toolchain.target).join(format!("{name}.sompkg"));
        let written = timings::time_in(Some(&name), "save", || {
            std::fs::create_dir_all(path.parent().unwrap_or(&folder))?;
            write_part(&path, &stamp, &checked.part())
        });
        Some(match written {
            Ok(()) => Built::Saved(path),
            Err(e) => Built::Unwritten(path, e),
        })
    }
}

/// What came of [`Session::build`].
pub enum Built {
    /// Saved there.
    Saved(PathBuf),
    Failed(Failed),
    /// Checked, but it couldn't be written there.
    Unwritten(PathBuf, std::io::Error),
}

fn failed(errors: Vec<Error>) -> Failed {
    Failed {
        errors,
        warnings: Vec::new(),
    }
}

/// The units a program is checked after, the standard library first and each library after
/// the ones it uses, with where each is saved and what it has to have been saved with.
pub(crate) struct Chain {
    /// The program's folder.
    root: PathBuf,
    std: (PathBuf, String),
    libraries: Vec<Member>,
}

/// A library in a [`Chain`].
struct Member {
    unit: Unit,
    /// The libraries it uses, itself among none of them.
    uses: Vec<String>,
    path: PathBuf,
    stamp: String,
}

impl Chain {
    pub(crate) fn of(path: &Path, options: &Options) -> Option<Chain> {
        let std = stdlib::root()?;
        let root = load::program_folder(path);
        let toolchain = &options.toolchain;
        let ordered = timings::time("dependencies", || order(path, &root, options));
        // Part of reading it: whether what's saved is still what it is.
        let std_stamp = timings::time_in(Some("std"), "read", || stamp(std, toolchain));
        let build = toolchain::build_dir(&root, &toolchain.target);
        let mut libraries: Vec<Member> = Vec::new();
        for (unit, uses) in ordered {
            let used: Vec<&str> = (libraries.iter())
                .filter(|l| uses.contains(&l.unit.0))
                .map(|l| l.stamp.as_str())
                .collect();
            let stamp = library_stamp(&std_stamp, &used, &unit.0, &unit.1, &toolchain.target);
            libraries.push(Member {
                path: build.join(format!("{}.sompkg", unit.0)),
                unit,
                uses,
                stamp,
            });
        }
        let std_path = toolchain::build_dir(std, &toolchain.target).join("std.sompkg");
        Some(Chain {
            root,
            std: (std_path, std_stamp),
            libraries,
        })
    }

    /// The folders of what it's made of: the standard library's, and each library's.
    pub(crate) fn folders(&self) -> Vec<PathBuf> {
        let std = stdlib::root().map(Path::to_path_buf);
        std.into_iter().chain(self.libraries.iter().map(|l| l.unit.1.clone())).collect()
    }

    /// The libraries that are checked, and kept, before the program: those before the first
    /// with unsaved changes, which is checked with the program, as the ones after it are.
    fn kept(&self, options: &Options) -> &[Member] {
        let edited = (self.libraries.iter()).position(|l| {
            options
                .overlay
                .keys()
                .any(|file| file.starts_with(&l.unit.1))
        });
        &self.libraries[..edited.unwrap_or(self.libraries.len())]
    }

    /// What it all has to be as saved: the last library's stamp says what came before it only
    /// through the libraries it uses, so every one's, of those that are kept.
    fn stamp(&self, options: &Options) -> String {
        let mut h = DefaultHasher::new();
        self.std.1.hash(&mut h);
        for library in self.kept(options) {
            library.stamp.hash(&mut h);
        }
        format!("{:016x}", h.finish())
    }

    pub(crate) fn saved_or_check(self, options: &Options) -> Option<Session> {
        let std = match timings::time_in(Some("std"), "read", || {
            (!options.no_cache)
                .then(|| read(&self.std.0, &self.std.1, options))
                .flatten()
        }) {
            Some(std) => std,
            None => {
                let std = Session::check(options).ok()?;
                // Not being able to save it, in a folder that can't be written to, only means
                // checking it again next time.
                let _ = timings::time_in(Some("std"), "save", || {
                    write(&self.std.0, &self.std.1, &std)
                });
                std
            }
        };
        let mut session = timings::time_in(Some("std"), "clone", || std.clone());
        // Those before one being edited, which is checked with the program, as it is.
        let libraries = self.kept(options);
        let saved = som_base::parallel::map(libraries, |library| {
            (!options.no_cache).then(|| read_part(&library.path, &library.stamp)).flatten()
        });
        let parts = Parts::of(saved);
        let (std, root, parts) = (&std, &self.root, &parts);
        std::thread::scope(|scope| {
            // Each that isn't as it's saved is checked beside the others, once those it uses are.
            for (i, library) in libraries.iter().enumerate().filter(|&(i, _)| parts.get(i).is_none()) {
                beside(scope, move || {
                    parts.wait_for_turn(i);
                    let check = || {
                        // Checked after only what it uses.
                        let mut own = std.clone();
                        for used in &library.uses {
                            let at = libraries.iter().position(|l| l.unit.0 == *used).ok_or(NoPart::Unreadable)?;
                            own.take_in(&parts.wait(at)?).ok_or(NoPart::Unreadable)?;
                        }
                        let checked = own.then(&library.unit, root, options).map_err(|_| NoPart::Errors)?;
                        Ok(Arc::new(checked.part()))
                    };
                    let part = std::panic::catch_unwind(std::panic::AssertUnwindSafe(check));
                    let (part, panic) = match part {
                        Ok(part) => (part, None),
                        Err(panic) => (Err(NoPart::Unreadable), Some(panic)),
                    };
                    parts.set(i, part.clone());
                    if let Some(panic) = panic {
                        std::panic::resume_unwind(panic);
                    }
                    if let Ok(part) = part {
                        let _ = timings::time_in(Some(&library.unit.0), "save", || {
                            write_part(&library.path, &library.stamp, &part)
                        });
                    }
                });
            }
            for (i, library) in libraries.iter().enumerate() {
                match parts.wait(i) {
                    Ok(part) => timings::time_in(Some(&library.unit.0), "merge", || session.take_in(&part))?,
                    // It's checked with the program, which says what's wrong, as those after it are.
                    Err(NoPart::Errors) => break,
                    Err(NoPart::Unreadable) => return None,
                }
            }
            Some(session)
        })
    }
}

/// Why there's no part of a library to take in.
#[derive(Clone, Copy)]
enum NoPart {
    /// It has errors, or one it uses does.
    Errors,
    /// What's saved of one it uses can't be read.
    Unreadable,
}

/// Each library's part, by its place in the chain, as it's read or checked: for those that wait for it.
struct Parts {
    parts: Mutex<Vec<Option<Result<Arc<Vec<u8>>, NoPart>>>>,
    more: Condvar,
}

/// How many libraries are checked at once: each has a session of its own, some hundreds of megabytes.
const AT_ONCE: usize = 6;

impl Parts {
    fn of(saved: Vec<Option<Vec<u8>>>) -> Parts {
        let parts = saved.into_iter().map(|part| part.map(|part| Ok(Arc::new(part)))).collect();
        Parts { parts: Mutex::new(parts), more: Condvar::new() }
    }

    fn get(&self, i: usize) -> Option<Result<Arc<Vec<u8>>, NoPart>> {
        self.parts.lock().unwrap_or_else(|e| e.into_inner())[i].clone()
    }

    fn set(&self, i: usize, part: Result<Arc<Vec<u8>>, NoPart>) {
        self.parts.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(part);
        self.more.notify_all();
    }

    /// Library `i`'s, once it's there.
    fn wait(&self, i: usize) -> Result<Arc<Vec<u8>>, NoPart> {
        let mut parts = self.parts.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let Some(part) = &parts[i] {
                return part.clone();
            }
            parts = self.more.wait(parts).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Waits until fewer than `AT_ONCE` of the libraries before `i` are still to be done: the ones
    /// it waits for among them, so there's always one that can go on.
    fn wait_for_turn(&self, i: usize) {
        let mut parts = self.parts.lock().unwrap_or_else(|e| e.into_inner());
        while parts[..i].iter().filter(|part| part.is_none()).count() >= AT_ONCE {
            parts = self.more.wait(parts).unwrap_or_else(|e| e.into_inner());
        }
    }
}

/// The libraries the program at `path` uses, each after the ones it uses, with the libraries
/// it uses itself. None if some use each other in a circle, or one name is two folders, or one
/// folder two names: then they're all loaded with the program, which says so.
fn order(path: &Path, root: &Path, options: &Options) -> Vec<(Unit, Vec<String>)> {
    let toolchain = &options.toolchain;
    let mut order = Vec::new();
    let mut using = Vec::new();
    for unit in load::packages_used(path, toolchain, &options.overlay) {
        if !visit(unit, root, toolchain, &mut order, &mut using) {
            return Vec::new();
        }
    }
    order
}

/// Puts `unit` in `order` after the libraries it uses. `using` are those whose own are being
/// put in order now: `false` if `unit` is one of them, a circle.
fn visit(
    unit: Unit,
    root: &Path,
    toolchain: &toolchain::Toolchain,
    order: &mut Vec<(Unit, Vec<String>)>,
    using: &mut Vec<String>,
) -> bool {
    // A name is one library, and a library one name: otherwise they're loaded with the
    // program, which says so.
    if order
        .iter()
        .any(|((name, folder), _)| (*name == unit.0) != (*folder == unit.1))
    {
        return false;
    }
    if order.iter().any(|((name, _), _)| *name == unit.0) {
        return true;
    }
    if using.contains(&unit.0) {
        return false;
    }
    using.push(unit.0.clone());
    let mut uses = Vec::new();
    for used in load::package_uses(&unit.0, &unit.1, root, toolchain) {
        uses.push(used.0.clone());
        if !visit(used, root, toolchain, order, using) {
            return false;
        }
    }
    // What it uses, and what those use: what it's checked after.
    let mut all = uses.clone();
    for used in &uses {
        if let Some((_, theirs)) = order.iter().find(|((name, _), _)| name == used) {
            for t in theirs {
                if !all.contains(t) {
                    all.push(t.clone());
                }
            }
        }
    }
    // In the order they're checked.
    all.sort_by_key(|n| order.iter().position(|((name, _), _)| name == n));
    using.pop();
    order.push((unit, all));
    true
}

/// Which build of the compiler this process is: its executable's path, size and time, read
/// once. Read again later, a rebuild since would be mistaken for this one, and a running
/// `som lsp` would save what its older code checked as the new build's.
pub fn this_build() -> &'static Option<(PathBuf, u64, Option<std::time::SystemTime>)> {
    static BUILD: OnceLock<Option<(PathBuf, u64, Option<std::time::SystemTime>)>> = OnceLock::new();
    BUILD.get_or_init(|| {
        let exe = std::env::current_exe().ok()?;
        let meta = std::fs::metadata(&exe).ok()?;
        Some((exe, meta.len(), meta.modified().ok()))
    })
}

/// What a saved library has to have been saved with: this format, this compiler, this
/// system, and the standard library's files as they are.
fn stamp(root: &Path, toolchain: &toolchain::Toolchain) -> String {
    let mut h = DefaultHasher::new();
    FORMAT.hash(&mut h);
    // The compiler: which build of it, by its executable as it was when this process started.
    this_build().hash(&mut h);
    env!("CARGO_PKG_VERSION").hash(&mut h);
    format!("{:?}", toolchain.target).hash(&mut h);
    // The standard library's files, every one.
    hash_files(
        root,
        |path| path.extension().is_some_and(|e| e == "som"),
        &mut h,
    );
    format!("// som std v{FORMAT} {:016x}", h.finish())
}

/// What library `name` in `folder` has to have been saved with: the standard library's
/// stamp `std`, the stamps of the libraries it uses, `used`, and every file of the library's,
/// its headers and scripts too, and the C libraries made of the C code it's built with, for `target`.
fn library_stamp(
    std: &str,
    used: &[&str],
    name: &str,
    folder: &Path,
    target: &toolchain::Target,
) -> String {
    let mut h = DefaultHasher::new();
    std.hash(&mut h);
    used.hash(&mut h);
    name.hash(&mut h);
    hash_files(folder, |_| true, &mut h);
    hash_made(folder, target, &mut h);
    format!("// som {name} v{FORMAT} {:016x}", h.finish())
}

/// Hashes the C libraries made for `target` in the package in `folder`, `.build/extern/<name>/lib<name>.a`, by
/// path, size and time: what's imported of one is what it has, and names its file, and one that isn't made is
/// an error that's kept with the package.
fn hash_made(folder: &Path, target: &toolchain::Target, h: &mut DefaultHasher) {
    for path in made_files(folder, target) {
        if let Ok(meta) = std::fs::metadata(&path) {
            (path, meta.len(), meta.modified().ok()).hash(h);
        }
    }
}

/// Where the C libraries made for `target` in the package in `folder` are, if they're made.
pub(crate) fn made_files(folder: &Path, target: &toolchain::Target) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let made = folder
        .join(toolchain::BUILD_DIR)
        .join(crate::extern_code::EXTERN_DIR);
    let Ok(entries) = std::fs::read_dir(made) else {
        return files;
    };
    let mut libraries: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    libraries.sort();
    for library in libraries {
        let Some(name) = library.file_name() else {
            continue;
        };
        for dir in crate::extern_dir::library_dirs(&library, target) {
            files.extend(target.library_files(&name.to_string_lossy()).into_iter().map(|file| dir.join(file)));
        }
    }
    files
}

/// Hashes the files in `dir` and its folders that are `wanted`, by path and contents.
fn hash_files(dir: &Path, wanted: impl Fn(&Path) -> bool, h: &mut DefaultHasher) {
    let mut files = Vec::new();
    collect_files(dir, &wanted, &mut files);
    files.sort();
    for file in files {
        file.hash(h);
        std::fs::read(&file).unwrap_or_default().hash(h);
    }
}

/// The files in `dir` and its folders that are `wanted`. Not those in a folder hidden with a `.`
/// (`.build`, `.git`), nor another package's, in a folder with an `@package.som` of its own: if this
/// one uses that, its stamp says so.
pub(crate) fn collect_files(dir: &Path, wanted: &impl Fn(&Path) -> bool, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let hidden = path.file_name().is_none_or(|n| n.to_string_lossy().starts_with('.'));
            if !hidden && !path.join(som_lang::PACKAGE_FILE).is_file() {
                collect_files(&path, wanted, files);
            }
        } else if wanted(&path) {
            files.push(path);
        }
    }
}

/// What's in the file at `path` after its stamp, if it was saved with `stamp`.
fn stamped(path: &Path, stamp: &str) -> Option<Vec<u8>> {
    use std::io::{BufRead, Read};
    let mut file = std::io::BufReader::new(std::fs::File::open(path).ok()?);
    // Only the stamp, of one that's out of date.
    let mut first = String::new();
    file.read_line(&mut first).ok()?;
    if first.trim_end_matches('\n') != stamp {
        return None;
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// The standard library saved at `path`, if it was saved with `stamp`.
fn read(path: &Path, stamp: &str, options: &Options) -> Option<Session> {
    let bytes = stamped(path, stamp)?;
    let mut rest = &bytes[..];
    let codec = bincode::DefaultOptions::new();
    use bincode::Options as _;
    let table: Vec<sources::Written> = codec.deserialize_from(&mut rest).ok()?;
    let saved: Saved = sources::reading(table, || codec.deserialize(rest)).ok()?;
    let mut ast = saved.ast;
    ast.system = Some(targets::system_condition(options.toolchain.target.os()));
    Some(Session {
        std_types: saved.typeck.table().count(),
        ast,
        resolved: saved.resolved,
        typeck: saved.typeck,
        toolchain: options.toolchain.clone(),
        units: vec![som_ast::STD_UNIT.to_string()],
        lowered: Vec::new(),
        opened: Vec::new(),
    })
}

/// The library part saved at `path`, if it was saved with `stamp`.
fn read_part(path: &Path, stamp: &str) -> Option<Vec<u8>> {
    use bincode::Options as _;
    let bytes = stamped(path, stamp)?;
    let opened: Vec<Opened> = bincode::DefaultOptions::new().deserialize_from(&mut &bytes[..]).ok()?;
    opened.iter().all(Opened::unchanged).then_some(bytes)
}

/// A file or folder compile-time code opened, and what was in it: what it worked out may be
/// something else once that is.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Opened {
    pub(crate) path: PathBuf,
    /// A hash of a file's contents, or of a folder's names: `None` if there was nothing there.
    pub(crate) held: Option<u64>,
}

impl Opened {
    pub(crate) fn now(path: PathBuf) -> Opened {
        Opened { held: held(&path), path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn unchanged(&self) -> bool {
        held(&self.path) == self.held
    }
}

fn held(path: &Path) -> Option<u64> {
    let mut h = DefaultHasher::new();
    if path.is_dir() {
        let mut names: Vec<_> = std::fs::read_dir(path).ok()?.flatten().map(|e| e.file_name()).collect();
        names.sort();
        names.hash(&mut h);
    } else {
        std::fs::read(path).ok()?.hash(&mut h);
    }
    Some(h.finish())
}

/// Writes the standard library's `library` to `path`, whole or not at all.
fn write(path: &Path, stamp: &str, library: &Session) -> std::io::Result<()> {
    use bincode::Options as _;
    let codec = bincode::DefaultOptions::new();
    let saved = SavedRef {
        ast: &library.ast,
        resolved: &library.resolved,
        typeck: &library.typeck,
    };
    let (body, table) = sources::writing(|| codec.serialize(&saved));
    let body = body.map_err(std::io::Error::other)?;
    let mut bytes = codec.serialize(&table).map_err(std::io::Error::other)?;
    bytes.extend(body);
    write_part(path, stamp, &bytes)
}

/// Writes `bytes` to `path` after `stamp`, whole or not at all.
fn write_part(path: &Path, stamp: &str, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension(format!("sompkg.{}", std::process::id()));
    let mut file = std::fs::File::create(&temp)?;
    writeln!(file, "{stamp}")?;
    file.write_all(bytes)?;
    drop(file);
    std::fs::rename(&temp, path)
}

#[cfg(test)]
mod shared {
    use super::*;

    /// Whether a session is kept for the program at `path`.
    fn kept(path: &Path) -> bool {
        SHARED.lock().unwrap().iter().any(|s| s.programs.contains(path))
    }

    #[test]
    fn a_session_is_kept_for_the_programs_checked_after_it() {
        let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
        let [a, b] = dirs.each_ref().map(|dir| dir.path());
        for path in [a, b] {
            std::fs::write(path.join("main.som"), "fn main() {}\n").unwrap();
        }
        let options = Options::default();
        let first = Session::shared(a, &options).unwrap();
        assert!(Arc::ptr_eq(&first, &Session::shared(b, &options).unwrap()));
        Session::let_go(a);
        assert!(!kept(a) && kept(b));
        assert!(Arc::ptr_eq(&first, &Session::shared(b, &options).unwrap()));
        Session::let_go(b);
        assert!(!kept(b));
    }
}
