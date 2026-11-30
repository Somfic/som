//! What each program exited with, by everything its run depends on: its generated C, the C
//! compiler, the flags, and the libraries it links. A case whose C hasn't changed isn't
//! compiled and run again, which is most of them after most compiler changes.
//!
//! Kept in `target/som-corpus-cache`, or in `$SOM_CORPUS_CACHE`; `SOM_CORPUS_CACHE=off`
//! turns it off. An entry is a file named by its key, holding the exit code. A hit touches
//! it, so entries no run has used in a while can be deleted by age (CI does).

use som_driver::Checked;
use som_driver::toolchain::{self, Toolchain};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

/// Changed when what an entry means changes, to start over.
const VERSION: u32 = 1;

pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    /// The cache, unless it's turned off or its folder can't be made.
    pub fn open() -> Option<Cache> {
        let dir = match std::env::var_os("SOM_CORPUS_CACHE") {
            Some(v) if v == "off" || v == "0" => return None,
            Some(v) if !v.is_empty() => PathBuf::from(v),
            _ => Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/som-corpus-cache"),
        };
        std::fs::create_dir_all(&dir).ok()?;
        Some(Cache { dir })
    }

    /// What the program `c` builds to exited with last time, if it's been run.
    pub fn get(&self, key: &str) -> Option<i32> {
        let path = self.dir.join(key);
        let code = std::fs::read_to_string(&path).ok()?.trim().parse().ok()?;
        if let Ok(file) = std::fs::File::options().write(true).open(&path) {
            let _ = file.set_modified(SystemTime::now());
        }
        Some(code)
    }

    pub fn put(&self, key: &str, code: i32) {
        // Written beside it and renamed, so a case running at the same time with the same
        // C never reads half of it.
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let temp = (self.dir).join(format!(".{key}.{}.{n}", std::process::id()));
        if std::fs::write(&temp, code.to_string()).is_ok() {
            let _ = std::fs::rename(&temp, self.dir.join(key));
        }
    }
}

/// Everything running the program built from `c` depends on.
pub fn key(checked: &Checked, c: &str) -> String {
    let feed = |h: &mut DefaultHasher| {
        VERSION.hash(h);
        c.hash(h);
        compiler_version(&checked.toolchain).hash(h);
        format!("{:?}", checked.toolchain).hash(h);
        toolchain::C_FLAGS.hash(h);
        checked.toolchain.target.link_flags().hash(h);
        format!("{:?}", toolchain::OptLevel::default()).hash(h);
        for library in &checked.libraries {
            library.hash(h);
            library_hash(library).hash(h);
        }
    };
    // Two 64-bit hashes, seeded apart: a collision would pass a case it shouldn't.
    let mut a = DefaultHasher::new();
    feed(&mut a);
    let mut b = DefaultHasher::new();
    "second".hash(&mut b);
    feed(&mut b);
    format!("{:016x}{:016x}", a.finish(), b.finish())
}

/// What the C compiler says its version is (and zig's, for `zig cc`), once per compiler.
fn compiler_version(toolchain: &Toolchain) -> String {
    static SEEN: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    let seen = SEEN.get_or_init(Default::default);
    if let Some(v) = seen.lock().unwrap().get(&toolchain.cc) {
        return v.clone();
    }
    let output = |mut cmd: std::process::Command| {
        cmd.output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    };
    // `zig cc --version` leaves an empty `a.o` wherever it runs.
    let mut version = output({
        let mut cmd = toolchain.c_command();
        cmd.arg("--version").current_dir(std::env::temp_dir());
        cmd
    });
    let program = toolchain.cc.split_whitespace().next().unwrap_or_default();
    if Path::new(program).file_stem().is_some_and(|s| s == "zig") {
        let mut cmd = std::process::Command::new(program);
        cmd.arg("version");
        version.push_str(&output(cmd));
    }
    let mut seen = seen.lock().unwrap();
    seen.entry(toolchain.cc.clone()).or_insert(version).clone()
}

/// A hash of a library file's contents, read once per file.
fn library_hash(path: &Path) -> u64 {
    static SEEN: OnceLock<Mutex<HashMap<PathBuf, u64>>> = OnceLock::new();
    let seen = SEEN.get_or_init(Default::default);
    if let Some(&h) = seen.lock().unwrap().get(path) {
        return h;
    }
    let mut h = DefaultHasher::new();
    std::fs::read(path).unwrap_or_default().hash(&mut h);
    let h = h.finish();
    seen.lock().unwrap().insert(path.to_path_buf(), h);
    h
}
