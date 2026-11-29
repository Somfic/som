//! The standard library, checked once for a system and kept: in memory for the corpus,
//! which checks many programs, and in `std/.build/[<triple>/]std.somlib` for `som` itself,
//! which would otherwise check it again for every program.

use som_ast::Ast;
use som_base::sources;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::{Error, Failed, Options, load, pipeline, stdlib, targets, timings, toolchain};

/// Changed whenever what's written changes in a way the compiler's own stamp wouldn't show.
const FORMAT: u32 = 1;

/// The standard library, loaded and checked once for a system, for programs checked after it
/// ([`crate::check_on`]) without checking it again.
pub struct Library {
    pub(crate) ast: Ast,
    pub(crate) resolved: som_resolve::Resolved,
    pub(crate) typeck: som_typeck::Base,
    pub(crate) toolchain: toolchain::Toolchain,
}

/// What's written of a [`Library`]: all but what's made again for the system.
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    ast: Ast,
    resolved: som_resolve::Resolved,
    typeck: som_typeck::Base,
}

impl Library {
    /// The standard library for `options`' system, checked now.
    pub fn check(options: &Options) -> Result<Library, Failed> {
        let failed = |errors: Vec<Error>| Failed {
            errors,
            warnings: Vec::new(),
        };
        let (mut ast, errors) = timings::time("load std", || load::load_std(&options.toolchain));
        if !errors.is_empty() {
            return Err(failed(errors.into_iter().map(Error::Load).collect()));
        }
        ast.settle_enum_value_params();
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
        })
    }

    /// The standard library for `options`' system, kept in memory for whatever else this
    /// process checks (an editor's), as long as its files and the compiler stay as they are:
    /// read or checked again when they don't. `None` if it can't be found, or has errors.
    pub fn shared(options: &Options) -> Option<Arc<Library>> {
        static SHARED: Mutex<Vec<(String, Arc<Library>)>> = Mutex::new(Vec::new());
        let root = stdlib::root()?;
        let stamp = stamp(root, &options.toolchain);
        let mut shared = SHARED.lock().ok()?;
        if let Some((_, library)) = shared.iter().find(|(s, _)| *s == stamp) {
            return Some(library.clone());
        }
        let library = Arc::new(Library::saved_or_check(options)?.ok()?);
        // One per system: an older one of the same is out of date.
        let target = format!("{:?}", options.toolchain.target);
        shared.retain(|(_, l)| format!("{:?}", l.toolchain.target) != target);
        shared.push((stamp, library.clone()));
        Some(library)
    }

    /// The standard library for `options`' system: as it was saved, if that was for this
    /// compiler and the standard library as it is now, or else checked now and saved.
    /// `None` if there's no standard library to be found.
    pub fn saved_or_check(options: &Options) -> Option<Result<Library, Failed>> {
        let root = stdlib::root()?;
        let path = toolchain::build_dir(root, &options.toolchain.target).join("std.somlib");
        let stamp = timings::time("stamp std", || stamp(root, &options.toolchain));
        if let Some(library) = timings::time("read std", || read(&path, &stamp, options)) {
            return Some(Ok(library));
        }
        let library = Library::check(options);
        if let Ok(library) = &library {
            // Not being able to save it, in a standard library that can't be written to, only
            // means checking it again next time.
            let _ = timings::time("write std", || write(&path, &stamp, library));
        }
        Some(library)
    }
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
    let mut files = Vec::new();
    collect_files(root, &mut files);
    files.sort();
    for file in files {
        file.hash(&mut h);
        std::fs::read(&file).unwrap_or_default().hash(&mut h);
    }
    format!("// som std v{FORMAT} {:016x}", h.finish())
}

/// The `.som` files in `dir` and its folders, but its `.build/`.
fn collect_files(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != toolchain::BUILD_DIR) {
                collect_files(&path, files);
            }
        } else if path.extension().is_some_and(|e| e == "som") {
            files.push(path);
        }
    }
}

/// The library saved at `path`, if it was saved with `stamp`.
fn read(path: &Path, stamp: &str, options: &Options) -> Option<Library> {
    let bytes = std::fs::read(path).ok()?;
    let newline = bytes.iter().position(|&b| b == b'\n')?;
    if &bytes[..newline] != stamp.as_bytes() {
        return None;
    }
    let mut rest = &bytes[newline + 1..];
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
}
