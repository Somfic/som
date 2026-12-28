//! A program built as several C files, compiled at once, with what each compiled to kept for
//! the next build: of a large program, one file takes a C compiler a long while, on one core,
//! and most of it is the same as last time (see `som_codegen::split`).

use crate::Checked;
use crate::build::{BuildError, BuildOptions, codegen_error, copy_modules, link_arguments};
use crate::{timings, toolchain};
use som_codegen::Unit;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

/// How many units a program is cut into. Fixed, so a function stays in its unit however big
/// the program gets; a program with fewer functions has some left empty.
const UNITS: usize = 32;

/// How many functions a program has to have to be worth cutting up: below it, one file takes
/// a moment, and the C compiler has little to optimize across it.
const LARGE: usize = 1000;

/// What `SOM_C_UNITS` says: `1` to build as one file, and any more to cut a program of any size
/// into that many.
const UNITS_VAR: &str = "SOM_C_UNITS";

/// Where each unit's object is kept, in a folder beside the program built.
const CACHE: &str = ".objects";

/// How long an object no build has used is kept.
const KEPT: Duration = Duration::from_secs(3 * 24 * 60 * 60);

/// Whether how many units a program is built as is said.
pub(crate) fn chosen() -> bool {
    std::env::var_os(UNITS_VAR).is_some()
}

/// How many units to cut `checked` into, if it's to be.
pub(crate) fn wanted(checked: &Checked) -> Option<usize> {
    // The profiler's counters and the stack's frames are one file's statics; the web page reads the one `.wasm`.
    if checked.toolchain.profiling || checked.toolchain.stack || checked.toolchain.target.os() == toolchain::Os::Web {
        return None;
    }
    if let Some(n) = std::env::var(UNITS_VAR)
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    {
        return (n > 1).then_some(n);
    }
    let functions = checked
        .mir
        .funcs
        .iter()
        .filter(|f| f.body.is_some())
        .count();
    (functions >= LARGE).then_some(UNITS)
}

/// Compiles `checked` as `count` units, and links them into `output`.
pub(crate) fn build(
    checked: &Checked,
    count: usize,
    output: &Path,
    options: &BuildOptions,
) -> Result<PathBuf, BuildError> {
    let units = timings::time_in(Some("C"), "emit", || {
        som_codegen::emit_c_units(&checked.mir, count)
    })
    .map_err(|e| codegen_error(checked, e))?;
    let objects = objects(&units, &checked.toolchain, output, options)?;
    link(checked, &objects, output, options)
}

/// Each of `units`' object, for the program built to `output`, beside which they're kept.
pub(crate) fn objects(
    units: &[Unit],
    toolchain: &toolchain::Toolchain,
    output: &Path,
    options: &BuildOptions,
) -> Result<Vec<PathBuf>, BuildError> {
    let output = toolchain.target.executable(output);
    let cache = output.parent().unwrap_or(Path::new(".")).join(CACHE);
    std::fs::create_dir_all(&cache).map_err(|e| BuildError::Io {
        path: cache.clone(),
        message: e.to_string(),
    })?;

    // What a unit's object depends on besides its text: the compiler, and how it's run.
    let mut compile = toolchain.c_command();
    // The units call each other, so what they define is visible to the linker, and to nothing
    // else: C's own functions of the same names stay what the libraries call.
    compile
        .args(toolchain::C_FLAGS)
        .arg(options.opt_level.flag())
        .arg("-fvisibility=hidden")
        .arg("-c");
    let identity = compiler_identity(toolchain);

    timings::time_in(Some("C"), "compile", || {
        compile_units(units, &compile, &identity, &cache, &output, options)
    })
}

/// Links `objects` into the program `checked`, at `output`.
pub(crate) fn link(
    checked: &Checked,
    objects: &[PathBuf],
    output: &Path,
    options: &BuildOptions,
) -> Result<PathBuf, BuildError> {
    let toolchain = &checked.toolchain;
    let output = toolchain.target.executable(output);

    let mut link = toolchain.c_command();
    link.arg("-o")
        .arg(&output)
        .args(objects)
        .args(link_arguments(checked));
    show(options, &link);
    let result = timings::time_in(Some("C"), "link", || link.output()).map_err(|e| {
        BuildError::NoCompiler {
            compiler: toolchain.cc.clone(),
            message: e.to_string(),
        }
    })?;
    if !result.status.success() {
        return Err(BuildError::LinkFailed {
            stderr: String::from_utf8_lossy(&result.stderr).into_owned(),
        });
    }
    forget_old(&output.parent().unwrap_or(Path::new(".")).join(CACHE));
    copy_modules(checked, &output)?;
    Ok(output)
}

/// Each unit's object, from the cache or compiled (up to as many at once as there are cores).
fn compile_units(
    units: &[Unit],
    compile: &Command,
    identity: &str,
    cache: &Path,
    output: &Path,
    options: &BuildOptions,
) -> Result<Vec<PathBuf>, BuildError> {
    static BUILDS: AtomicUsize = AtomicUsize::new(0);
    let build = BUILDS.fetch_add(1, Ordering::Relaxed);
    let stem = output
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("program");
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<Result<PathBuf, BuildError>>>> =
        Mutex::new((0..units.len()).map(|_| None).collect());
    let workers = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(units.len());
    // The biggest first, so the last to finish is a small one.
    let mut order: Vec<usize> = (0..units.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(units[i].source.len()));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let Some(&i) = order.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        return;
                    };
                    let unit = &units[i];
                    let c_file = std::env::temp_dir().join(format!(
                        "som-{}-{build}-{stem}-{}.c",
                        std::process::id(),
                        unit.name
                    ));
                    let result = compile_unit(unit, compile, identity, cache, &c_file, options);
                    results.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(result);
                }
            });
        }
    });
    let results = results.into_inner().unwrap_or_else(|e| e.into_inner());
    results
        .into_iter()
        .map(|r| r.expect("every unit was compiled"))
        .collect()
}

/// `unit`'s object: the one kept for its text if there is one, or compiled from `c_file`.
fn compile_unit(
    unit: &Unit,
    compile: &Command,
    identity: &str,
    cache: &Path,
    c_file: &Path,
    options: &BuildOptions,
) -> Result<PathBuf, BuildError> {
    let key = key(&unit.source, compile, identity);
    let object = cache.join(format!("{key}.o"));
    if let Ok(file) = std::fs::File::options().write(true).open(&object) {
        // Used, so it isn't forgotten.
        let _ = file.set_modified(SystemTime::now());
        return Ok(object);
    }
    std::fs::write(c_file, &unit.source).map_err(|e| BuildError::Io {
        path: c_file.to_path_buf(),
        message: e.to_string(),
    })?;
    // Made beside it and renamed, so a build running at the same time never links half of one.
    let made = cache.join(format!(".{key}.{}.o", std::process::id()));
    let mut cmd = Command::new(compile.get_program());
    cmd.args(compile.get_args())
        .arg("-o")
        .arg(&made)
        .arg(c_file);
    show(options, &cmd);
    let result = cmd.output().map_err(|e| BuildError::NoCompiler {
        compiler: compile.get_program().to_string_lossy().into_owned(),
        message: e.to_string(),
    })?;
    if !result.status.success() {
        let _ = std::fs::remove_file(&made);
        return Err(BuildError::CompilerFailed {
            stderr: String::from_utf8_lossy(&result.stderr).into_owned(),
            c_file: c_file.to_path_buf(),
        });
    }
    let _ = std::fs::remove_file(c_file);
    std::fs::rename(&made, &object).map_err(|e| BuildError::Io {
        path: object.clone(),
        message: e.to_string(),
    })?;
    Ok(object)
}

fn show(options: &BuildOptions, cmd: &Command) {
    if let Some(show) = options.on_command {
        let words = std::iter::once(cmd.get_program()).chain(cmd.get_args());
        let words: Vec<String> = words.map(|a| a.to_string_lossy().into_owned()).collect();
        show(&words.join(" "));
    }
}

/// A name for what `unit`'s object is made of: its text and how it's compiled, which two
/// 64-bit hashes, seeded apart, tell from any other.
fn key(unit: &str, compile: &Command, identity: &str) -> String {
    let feed = |h: &mut DefaultHasher| {
        unit.hash(h);
        identity.hash(h);
        compile.get_program().hash(h);
        for arg in compile.get_args() {
            arg.hash(h);
        }
    };
    let mut a = DefaultHasher::new();
    feed(&mut a);
    let mut b = DefaultHasher::new();
    "second".hash(&mut b);
    feed(&mut b);
    format!("{:016x}{:016x}", a.finish(), b.finish())
}

/// Which C compiler `toolchain` has: the file its command is, that file's size and when it was changed.
pub(crate) fn compiler_file(toolchain: &toolchain::Toolchain) -> Option<(PathBuf, u64, Option<SystemTime>)> {
    let command = toolchain.c_command();
    let program = Path::new(command.get_program());
    let path = std::env::var_os("PATH").unwrap_or_default();
    let named = match program.components().count() {
        1 => std::env::split_paths(&path).map(|dir| dir.join(program)).find(|file| file.is_file())?,
        _ => program.to_path_buf(),
    };
    let file = named.canonicalize().ok()?;
    let meta = std::fs::metadata(&file).ok()?;
    Some((file, meta.len(), meta.modified().ok()))
}

/// Which C compiler it is, as it says: a new one makes new objects. Asked once a process.
pub(crate) fn compiler_identity(toolchain: &toolchain::Toolchain) -> String {
    static SAID: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    // Held while it's asked, so a build that needs it waits for whoever asked first.
    let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, identity)) = said.iter().find(|(cc, _)| *cc == toolchain.cc) {
        return identity.clone();
    }
    let compile = toolchain.c_command();
    let mut cmd = Command::new(compile.get_program());
    // `zig cc` is a program and an argument.
    cmd.args(
        compile
            .get_args()
            .take_while(|a| !a.to_string_lossy().starts_with('-')),
    );
    // Zig leaves an empty `a.o` wherever this runs.
    cmd.arg("--version").current_dir(std::env::temp_dir());
    let identity = match cmd.output() {
        Ok(out) => String::from_utf8_lossy(&out.stdout).into_owned(),
        Err(_) => String::new(),
    };
    said.push((toolchain.cc.clone(), identity.clone()));
    identity
}

/// Notes that `object` is used, so it's kept.
pub(crate) fn used(object: &Path) {
    if let Ok(file) = std::fs::File::options().append(true).open(object) {
        let _ = file.set_modified(SystemTime::now());
    }
}

/// Deletes the objects no build has used for a while: they're touched when they are.
fn forget_old(cache: &Path) {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let old = (entry.metadata().and_then(|m| m.modified()).ok())
            .and_then(|at| now.duration_since(at).ok())
            .is_some_and(|age| age > KEPT);
        if old {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}
