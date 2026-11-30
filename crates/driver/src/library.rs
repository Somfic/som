//! The standard library, checked once for a system and kept: in memory for the corpus,
//! which checks many programs, and in `std/.build/[<triple>/]std.somlib` for `som` itself,
//! which would otherwise check it again for every program.
//!
//! A library a program uses (`use wgpu;`) is a unit of its own too, checked after the
//! standard library and the libraries it uses, and kept in the program's
//! `.build/[<triple>/]<library>.somlib`: what's checked before the program is a chain of
//! units, each loaded, resolved and type checked on the one before, so only the program is
//! checked again when only it changes. Libraries can't use each other in a circle: a unit
//! has to be checked before the units that use it.

use som_ast::Ast;
use som_base::sources;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::{Error, Failed, Options, load, pipeline, stdlib, targets, timings, toolchain};

/// Changed whenever what's written changes in a way the compiler's own stamp wouldn't show.
const FORMAT: u32 = 2;

/// The standard library, and the libraries after it, loaded and checked once for a system,
/// for programs checked after them ([`crate::check_on`]) without checking them again.
pub struct Library {
    pub(crate) ast: Ast,
    pub(crate) resolved: som_resolve::Resolved,
    pub(crate) typeck: som_typeck::Base,
    pub(crate) toolchain: toolchain::Toolchain,
    /// The libraries checked after the standard library, in order.
    libraries: Vec<String>,
}

/// What's written of a [`Library`]: all but what's made again for the system.
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    ast: Ast,
    resolved: som_resolve::Resolved,
    typeck: som_typeck::Base,
    libraries: Vec<String>,
}

/// A library, by its name and folder: `wgpu`, `libs/wgpu`.
type Unit = (String, PathBuf);

impl Library {
    /// The standard library for `options`' system, checked now.
    pub fn check(options: &Options) -> Result<Library, Failed> {
        let (mut ast, errors) = timings::time("load std", || load::load_std(&options.toolchain));
        if !errors.is_empty() {
            return Err(failed(errors.into_iter().map(Error::Load).collect()));
        }
        ast.settle_enum_value_params(0);
        let (resolved, errors) = timings::time("resolve std", || som_resolve::resolve_unit(&ast));
        if !errors.is_empty() {
            return Err(failed(errors.into_iter().map(Error::Resolve).collect()));
        }
        let pointer_bytes = options.toolchain.target.pointer_bytes();
        let (_, errors, typeck) = timings::time("typecheck std", || {
            pipeline::typecheck_unit_rounds(&ast, &resolved.names, pointer_bytes, pipeline::Rounds::Keep)
        });
        if !errors.is_empty() {
            return Err(failed(errors));
        }
        Ok(Library {
            ast,
            resolved,
            typeck: typeck.expect("kept"),
            toolchain: options.toolchain.clone(),
            libraries: Vec::new(),
        })
    }

    /// These units, and library `name` in `folder` checked now after them, for the program in
    /// `root`.
    fn then(&self, (name, folder): &Unit, root: &Path, options: &Options) -> Result<Library, Failed> {
        let toolchain = &options.toolchain;
        let (mut ast, errors) = timings::time(&format!("load {name}"), || {
            load::load_library_on(&self.ast, name, folder, root, toolchain)
        });
        if !errors.is_empty() {
            return Err(failed(errors.into_iter().map(Error::Load).collect()));
        }
        ast.settle_enum_value_params(ast.unit);
        let (resolved, errors) = timings::time(&format!("resolve {name}"), || {
            som_resolve::resolve_unit_after(&ast, &self.resolved)
        });
        if !errors.is_empty() {
            return Err(failed(errors.into_iter().map(Error::Resolve).collect()));
        }
        let pointer_bytes = toolchain.target.pointer_bytes();
        let rounds = pipeline::Rounds::KeepAfter(&self.typeck);
        let (_, errors, typeck) = timings::time(&format!("typecheck {name}"), || {
            pipeline::typecheck_unit_rounds(&ast, &resolved.names, pointer_bytes, rounds)
        });
        if !errors.is_empty() {
            return Err(failed(errors));
        }
        let mut libraries = self.libraries.clone();
        libraries.push(name.clone());
        Ok(Library {
            ast,
            resolved,
            typeck: typeck.expect("kept"),
            toolchain: toolchain.clone(),
            libraries,
        })
    }

    /// What the program at `path` is checked after, kept in memory for whatever else this
    /// process checks (an editor's), as long as their files and the compiler stay as they are:
    /// read or checked again when they don't. `None` if the standard library can't be found,
    /// or has errors.
    pub fn shared(path: &Path, options: &Options) -> Option<Arc<Library>> {
        static SHARED: Mutex<Vec<(String, Arc<Library>)>> = Mutex::new(Vec::new());
        let chain = Chain::of(path, options)?;
        let stamp = chain.stamps.last().expect("the standard library's, at least").clone();
        let mut shared = SHARED.lock().ok()?;
        if let Some((_, library)) = shared.iter().find(|(s, _)| *s == stamp) {
            return Some(library.clone());
        }
        let library = Arc::new(chain.saved_or_check(options)?);
        // One per system and libraries: an older one of the same is out of date.
        let same = |l: &Library| {
            format!("{:?}", l.toolchain.target) == format!("{:?}", library.toolchain.target)
                && l.libraries == library.libraries
        };
        shared.retain(|(_, l)| !same(l));
        shared.push((stamp, library.clone()));
        Some(library)
    }

    /// What the program at `path` is checked after: the standard library, and each library it
    /// uses after those that library uses, as saved, if that was for this compiler and their
    /// files as they are now, or else checked now and saved. A library with errors, and those
    /// after it, are left for the program to load, which says what's wrong where it is. `None`
    /// if there's no standard library to be found, or it has errors.
    pub fn saved_or_check(path: &Path, options: &Options) -> Option<Library> {
        Chain::of(path, options)?.saved_or_check(options)
    }
}

fn failed(errors: Vec<Error>) -> Failed {
    Failed {
        errors,
        warnings: Vec::new(),
    }
}

/// The units a program is checked after, the standard library first, with where each is
/// saved and what it has to have been saved with.
struct Chain {
    /// The program's folder.
    root: PathBuf,
    libraries: Vec<Unit>,
    paths: Vec<PathBuf>,
    stamps: Vec<String>,
}

impl Chain {
    fn of(path: &Path, options: &Options) -> Option<Chain> {
        let std = stdlib::root()?;
        let root = load::program_folder(path);
        let toolchain = &options.toolchain;
        let libraries = timings::time("libraries", || order(path, &root, options));
        let mut paths = vec![toolchain::build_dir(std, &toolchain.target).join("std.somlib")];
        let mut stamps = vec![timings::time("stamp std", || stamp(std, toolchain))];
        for (name, folder) in &libraries {
            let build = toolchain::build_dir(&root, &toolchain.target);
            paths.push(build.join(format!("{name}.somlib")));
            stamps.push(library_stamp(stamps.last().expect("std's"), name, folder));
        }
        Some(Chain {
            root,
            libraries,
            paths,
            stamps,
        })
    }

    fn saved_or_check(self, options: &Options) -> Option<Library> {
        // The last unit saved as it is now: the ones before it are in it.
        let saved = (0..self.paths.len()).rev().find_map(|i| {
            let read = timings::time("read units", || read(&self.paths[i], &self.stamps[i], options));
            read.map(|library| (i, library))
        });
        let (mut at, mut library) = match saved {
            Some(saved) => saved,
            None => {
                let library = Library::check(options).ok()?;
                // Not being able to save it, in a folder that can't be written to, only means
                // checking it again next time.
                let _ = timings::time("write std", || write(&self.paths[0], &self.stamps[0], &library));
                (0, library)
            }
        };
        while let Some(unit) = self.libraries.get(at) {
            // Being edited: checked with the program, which says what's wrong in it as it is.
            if options.overlay.keys().any(|file| file.starts_with(&unit.1)) {
                break;
            }
            let Ok(next) = library.then(unit, &self.root, options) else {
                break;
            };
            at += 1;
            let _ = timings::time("write units", || write(&self.paths[at], &self.stamps[at], &next));
            library = next;
        }
        Some(library)
    }
}

/// The libraries the program at `path` uses, each after the ones it uses. None if some use
/// each other in a circle: then they're all loaded with the program, which says so.
fn order(path: &Path, root: &Path, options: &Options) -> Vec<Unit> {
    let toolchain = &options.toolchain;
    let mut order = Vec::new();
    let mut using = Vec::new();
    for unit in load::libraries_used(path, toolchain, &options.overlay) {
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
    order: &mut Vec<Unit>,
    using: &mut Vec<String>,
) -> bool {
    if order.iter().any(|(name, _)| *name == unit.0) {
        return true;
    }
    if using.contains(&unit.0) {
        return false;
    }
    using.push(unit.0.clone());
    for used in load::library_uses(&unit.0, &unit.1, root, toolchain) {
        if !visit(used, root, toolchain, order, using) {
            return false;
        }
    }
    using.pop();
    order.push(unit);
    true
}

/// What a saved library has to have been saved with: this format, this compiler, this
/// system, and the standard library's files as they are.
fn stamp(root: &Path, toolchain: &toolchain::Toolchain) -> String {
    let mut h = DefaultHasher::new();
    FORMAT.hash(&mut h);
    // The compiler: which build of it, by its executable.
    if let Ok(exe) = std::env::current_exe()
        && let Ok(meta) = std::fs::metadata(&exe)
    {
        exe.hash(&mut h);
        meta.len().hash(&mut h);
        meta.modified().ok().hash(&mut h);
    }
    env!("CARGO_PKG_VERSION").hash(&mut h);
    format!("{:?}", toolchain.target).hash(&mut h);
    // The standard library's files, every one.
    hash_files(root, |path| path.extension().is_some_and(|e| e == "som"), &mut h);
    format!("// som std v{FORMAT} {:016x}", h.finish())
}

/// What library `name` in `folder`, checked after the unit stamped `before`, has to have been
/// saved with: that, and every file of the library's, its headers and scripts too.
fn library_stamp(before: &str, name: &str, folder: &Path) -> String {
    let mut h = DefaultHasher::new();
    before.hash(&mut h);
    name.hash(&mut h);
    hash_files(folder, |_| true, &mut h);
    format!("// som {name} v{FORMAT} {:016x}", h.finish())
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

/// The files in `dir` and its folders that are `wanted`, but those in `.build/`.
fn collect_files(dir: &Path, wanted: &impl Fn(&Path) -> bool, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != toolchain::BUILD_DIR) {
                collect_files(&path, wanted, files);
            }
        } else if wanted(&path) {
            files.push(path);
        }
    }
}

/// The library saved at `path`, if it was saved with `stamp`.
fn read(path: &Path, stamp: &str, options: &Options) -> Option<Library> {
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
    let mut rest = &bytes[..];
    let codec = bincode::DefaultOptions::new();
    use bincode::Options as _;
    let table: Vec<sources::Written> = codec.deserialize_from(&mut rest).ok()?;
    let saved: Saved = sources::reading(table, || codec.deserialize(rest)).ok()?;
    let mut ast = saved.ast;
    ast.system = Some(targets::system_condition(options.toolchain.target.os()));
    Some(Library {
        ast,
        resolved: saved.resolved,
        typeck: saved.typeck,
        toolchain: options.toolchain.clone(),
        libraries: saved.libraries,
    })
}

/// Writes `library` to `path`, whole or not at all.
fn write(path: &Path, stamp: &str, library: &Library) -> std::io::Result<()> {
    use bincode::Options as _;
    let codec = bincode::DefaultOptions::new();
    let saved = SavedRef {
        ast: &library.ast,
        resolved: &library.resolved,
        typeck: &library.typeck,
        libraries: &library.libraries,
    };
    let (body, table) = sources::writing(|| codec.serialize(&saved));
    let body = body.map_err(std::io::Error::other)?;
    let table = codec.serialize(&table).map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension(format!("somlib.{}", std::process::id()));
    let mut file = std::fs::File::create(&temp)?;
    writeln!(file, "{stamp}")?;
    file.write_all(&table)?;
    file.write_all(&body)?;
    drop(file);
    std::fs::rename(&temp, path)
}

/// [`Saved`], borrowed, for writing.
#[derive(serde::Serialize)]
struct SavedRef<'a> {
    ast: &'a Ast,
    resolved: &'a som_resolve::Resolved,
    typeck: &'a som_typeck::Base,
    libraries: &'a [String],
}
