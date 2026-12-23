//! Whether a program's executable is up to date: built by this compiler, the same way, from
//! files that are all as they were. Then building it again would make the same executable,
//! and isn't done.
//!
//! What it was built from is written beside it once it's built, `.build/level.inputs`: every
//! source file of every unit (the standard library's, its packages', its own), the `.som`
//! files each of their folders had, what compile-time code opened, the C headers its imports were made from, the libraries
//! it links, which packages it's given (`@package.lock` and `@package.local`), and the executable
//! itself. Each file is known by its size and time, and a source
//! file by its contents too, so one that's only touched, or checked out again as it was,
//! doesn't count as changed.

use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::session::Opened;
use crate::{Checked, Options};

/// Changed whenever what's written changes, or what it has to cover.
const FORMAT: u32 = 3;

/// How a program is built, all that isn't in its files: this compiler, the options, and what
/// else is asked for, `extra` (`-O2`). Two builds with the same key from the same files make
/// the same executable.
pub fn key(options: &Options, extra: &[&str]) -> String {
    let mut h = DefaultHasher::new();
    FORMAT.hash(&mut h);
    crate::this_build().hash(&mut h);
    env!("CARGO_PKG_VERSION").hash(&mut h);
    format!("{:?}", options.toolchain).hash(&mut h);
    (options.test, options.no_optimize, options.every_system, options.strict).hash(&mut h);
    extra.hash(&mut h);
    // Where `cc`, or `zig`, is found.
    std::env::var_os("PATH").hash(&mut h);
    format!("// som build v{FORMAT} {:016x}", h.finish())
}

/// Where what `output` was built from is written.
fn inputs_file(output: &Path) -> PathBuf {
    output.with_extension("inputs")
}

/// The executable at `exe`, built to `output`, if it's up to date: built with `key` from
/// files that are all as they were then.
pub fn up_to_date(output: &Path, exe: &Path, key: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(inputs_file(output)) else {
        return false;
    };
    let mut lines = text.lines();
    if lines.next() != Some(key) {
        return false;
    }
    let mut built = false;
    for line in lines {
        let Some(input) = Input::parse(line) else {
            return false;
        };
        if !input.unchanged() {
            return false;
        }
        built |= matches!(&input, Input::File { path, .. } if path == exe);
    }
    built
}

/// Writes what `checked` was built from, the executable at `exe` among it, for
/// [`up_to_date`]. Not if a file changed since `started`, when the build began: it may have
/// been read as it was before. Nor if there's a file it can't say: then it's built again
/// next time.
pub fn record(checked: &Checked, output: &Path, exe: &Path, key: &str, started: SystemTime) {
    let path = inputs_file(output);
    // Last time's is out of date whatever comes of this.
    let _ = std::fs::remove_file(&path);
    let Some(inputs) = inputs(checked, exe) else {
        return;
    };
    let mut text = format!("{key}\n");
    for input in &inputs {
        // The executable is written by this build: only what it read has to be older.
        let read = !matches!(input, Input::File { path, .. } if path == exe);
        if read && input.changed_since(started) {
            return;
        }
        let Some(line) = input.line() else {
            return;
        };
        text.push_str(&line);
        text.push('\n');
    }
    let temp = path.with_extension(format!("inputs.{}", std::process::id()));
    if std::fs::write(&temp, text).is_err() || std::fs::rename(&temp, &path).is_err() {
        let _ = std::fs::remove_file(&temp);
    }
}

/// Everything `checked` was built from, and its executable `exe`. `None` if one can't be
/// read.
fn inputs(checked: &Checked, exe: &Path) -> Option<Vec<Input>> {
    let mut inputs = Vec::new();
    let mut folders: BTreeSet<&Path> = BTreeSet::new();
    let mut headers: BTreeSet<PathBuf> = BTreeSet::new();
    for module in checked.ast.modules.iter() {
        folders.insert(&module.path);
        for source in &module.files {
            // A source with no file is generated, from what the key says: `<target>`, the
            // system's.
            let Some(path) = source.path() else {
                continue;
            };
            if path
                .to_str()
                .is_some_and(|p| p.starts_with('<') && p.ends_with('>'))
            {
                continue;
            }
            inputs.push(Input::file(path, Some(hash(source.content().as_bytes())))?);
            // An import: what it was made from.
            for (header, _) in crate::origins(path).into_values() {
                headers.insert(header);
            }
        }
    }
    for folder in folders.into_iter().filter(|f| f.is_dir()) {
        inputs.push(Input::folder(folder)?);
    }
    for file in headers.iter().chain(&checked.libraries) {
        inputs.push(Input::file(file, None)?);
    }
    inputs.extend(checked.opened.iter().map(|o| Input::Opened(o.clone())));
    let program = checked.ast.modules.iter().find(|m| m.unit.is_empty());
    if let Some(program) = program {
        inputs.push(Input::packages(&program.path));
    }
    inputs.push(Input::file(exe, None)?);
    Some(inputs)
}

/// Something a program was built from.
enum Input {
    /// A file, as it was: its size and time, and its contents' hash if it's a source.
    File {
        path: PathBuf,
        size: u64,
        time: u128,
        hash: Option<u64>,
    },
    /// A folder: the `.som` files it had, by name, which are what's loaded of it. Not its
    /// time, which an editor's swap file changes.
    Folder { path: PathBuf, sources: u64 },
    /// What the `@package.lock` and `@package.local` that go for the program in the folder say, as
    /// a hash: which commit or folder each git package is.
    Packages { path: PathBuf, said: u64 },
    /// What compile-time code opened, there or not.
    Opened(Opened),
}

impl Input {
    fn file(path: &Path, hash: Option<u64>) -> Option<Input> {
        let (size, time) = stat(path)?;
        Some(Input::File {
            path: path.to_path_buf(),
            size,
            time,
            hash,
        })
    }

    fn folder(path: &Path) -> Option<Input> {
        Some(Input::Folder {
            path: path.to_path_buf(),
            sources: sources_in(path)?,
        })
    }

    fn packages(root: &Path) -> Input {
        Input::Packages {
            path: root.to_path_buf(),
            said: packages_said(root),
        }
    }

    /// Whether it's a file changed at `started` or after, or when can't be said.
    fn changed_since(&self, started: SystemTime) -> bool {
        let Input::File { time, .. } = self else {
            return false;
        };
        let Ok(started) = started.duration_since(UNIX_EPOCH) else {
            return true;
        };
        *time >= started.as_nanos()
    }

    /// Whether it's as it was.
    fn unchanged(&self) -> bool {
        match self {
            Input::File {
                path,
                size,
                time,
                hash: wanted,
            } => match stat(path) {
                Some((s, t)) if s == *size && t == *time => true,
                // Only touched, or written again as it was.
                Some((s, _)) if s == *size => wanted.is_some_and(|wanted| {
                    std::fs::read(path).is_ok_and(|bytes| self::hash(&bytes) == wanted)
                }),
                _ => false,
            },
            Input::Folder { path, sources } => sources_in(path) == Some(*sources),
            Input::Packages { path, said } => packages_said(path) == *said,
            Input::Opened(opened) => opened.unchanged(),
        }
    }

    /// It, as a line of the file it's written in: `None` if its path can't be one.
    fn line(&self) -> Option<String> {
        let path = |p: &Path| {
            let p = p.to_str()?;
            (!p.contains(['\n', '\t'])).then(|| p.to_string())
        };
        Some(match self {
            Input::File {
                path: p,
                size,
                time,
                hash,
            } => {
                let hash = hash.map_or("-".to_string(), |h| format!("{h:016x}"));
                format!("f\t{size}\t{time}\t{hash}\t{}", path(p)?)
            }
            Input::Folder { path: p, sources } => format!("d\t{sources:016x}\t{}", path(p)?),
            Input::Packages { path: p, said } => format!("p\t{said:016x}\t{}", path(p)?),
            Input::Opened(opened) => {
                let held = opened.held.map_or("-".to_string(), |h| format!("{h:016x}"));
                format!("o\t{held}\t{}", path(&opened.path)?)
            }
        })
    }

    fn parse(line: &str) -> Option<Input> {
        let mut parts = line.split('\t');
        match parts.next()? {
            "f" => {
                let size = parts.next()?.parse().ok()?;
                let time = parts.next()?.parse().ok()?;
                let hash = match parts.next()? {
                    "-" => None,
                    h => Some(u64::from_str_radix(h, 16).ok()?),
                };
                let path = PathBuf::from(parts.next()?);
                Some(Input::File {
                    path,
                    size,
                    time,
                    hash,
                })
            }
            "d" => {
                let sources = u64::from_str_radix(parts.next()?, 16).ok()?;
                let path = PathBuf::from(parts.next()?);
                Some(Input::Folder { path, sources })
            }
            "p" => {
                let said = u64::from_str_radix(parts.next()?, 16).ok()?;
                let path = PathBuf::from(parts.next()?);
                Some(Input::Packages { path, said })
            }
            "o" => {
                let held = match parts.next()? {
                    "-" => None,
                    h => Some(u64::from_str_radix(h, 16).ok()?),
                };
                let path = PathBuf::from(parts.next()?);
                Some(Input::Opened(Opened { path, held }))
            }
            _ => None,
        }
    }
}

/// A file's size and time, in nanoseconds since 1970.
fn stat(path: &Path) -> Option<(u64, u128)> {
    let meta = std::fs::metadata(path).ok()?;
    let time = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((meta.len(), time.as_nanos()))
}

/// What says which commit or folder each git package of the program in `root` is, as a hash.
fn packages_said(root: &Path) -> u64 {
    let mut h = DefaultHasher::new();
    std::fs::read(root.join(som_lang::LOCK_FILE))
        .unwrap_or_default()
        .hash(&mut h);
    if let Some(file) = crate::package::local_file(root) {
        std::fs::read(&file).unwrap_or_default().hash(&mut h);
        file.hash(&mut h);
    }
    h.finish()
}

/// The `.som` files in `folder`, by name, as a hash.
fn sources_in(folder: &Path) -> Option<u64> {
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            crate::load::is_source(p) || p.file_name().is_some_and(|n| n == som_lang::PACKAGE_FILE)
        })
        .filter_map(|p| p.file_name().map(|n| n.to_os_string()))
        .collect();
    names.sort();
    let mut h = DefaultHasher::new();
    names.hash(&mut h);
    Some(h.finish())
}

fn hash(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}
