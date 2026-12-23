//! `.build/extern/<name>/`: the C library som makes of the C code a package is built with (`Dependency::Extern`,
//! `extern_code.rs`), found from the file that names it, the first one up the directories: `use stb` in
//! `packages/image/image.som` finds `packages/image/.build/extern/stb`, the package's own.
//!
//! A C library's folder holds its header, `<name>.h` anywhere in it, and what it builds,
//! `lib<name>.a` in it or in its `build/`. Every directory in it with a header is where the
//! header's own `#include`s are looked for. Its `link` file names more to link with: `-lstdc++`.

use std::path::{Path, PathBuf};

use crate::toolchain::Target;

/// Where a C library's folder keeps what it builds, if not beside its header.
const BUILD: &str = "build";
const HEADER_EXTENSION: &str = "h";

/// The folder `.build/extern/<name>` nearest up from `folder`: what som made of the C code a package is built with.
pub(crate) fn find(name: &str, folder: &Path) -> Option<PathBuf> {
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." {
        return None;
    }
    let start = std::path::absolute(folder).ok()?;
    start
        .ancestors()
        .map(|dir| {
            dir.join(som_lang::BUILD_DIR)
                .join(crate::extern_code::EXTERN_DIR)
                .join(name)
        })
        .find(|candidate| candidate.is_dir())
        .map(|found| crate::load::tidy(&found))
}

/// The C library folder `path` is inside, the `.build/extern/<name>` nearest up from it.
pub(crate) fn containing(path: &Path) -> Option<PathBuf> {
    let path = std::path::absolute(path).ok()?;
    path.ancestors()
        .find(|dir| is_extern(dir))
        .map(Path::to_path_buf)
}

/// Whether `dir` is made of C code: `.build/extern/<name>`.
fn is_extern(dir: &Path) -> bool {
    let parent = dir.parent();
    parent
        .and_then(Path::file_name)
        .is_some_and(|p| p == crate::extern_code::EXTERN_DIR)
        && parent
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .is_some_and(|p| p == som_lang::BUILD_DIR)
}

/// Where in a C library's folder it's made for `target`: the folder itself for the system som runs
/// on, and one in it named like the target for another, `.build/extern/stb/wasm32-wasi`.
pub(crate) fn made_in(folder: &Path, target: &Target) -> PathBuf {
    match target.triple() {
        Some(triple) => folder.join(triple.name()),
        None => folder.to_path_buf(),
    }
}

/// Where a C library folder's library file for `target` is looked for: where it's made, and for the
/// system som runs on its `build/`.
pub(crate) fn library_dirs(folder: &Path, target: &Target) -> Vec<PathBuf> {
    let made = made_in(folder, target);
    match target.is_cross() {
        true => vec![made],
        false => vec![made, folder.join(BUILD)],
    }
}

/// The directories whose headers are the C library's own, besides those named like it, which its folder's
/// `headers` file says, a path a line: what a package says its C code's `headers` are.
pub(crate) fn own_header_dirs(folder: &Path) -> Vec<PathBuf> {
    let text = std::fs::read_to_string(folder.join("headers")).unwrap_or_default();
    text.lines()
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect()
}

/// The flags a C library's folder says the program is linked with besides the library itself:
/// the words of its `link` file, and of `link.<os>` (`link.linux`, `link.macos`, `link.windows`,
/// `link.web`) for the system being built for, where the library needs what it doesn't hold, such
/// as `-lstdc++` for one written in C++. A `#` starts a comment that goes to the end of its line.
pub(crate) fn link_flags(folder: &Path, os: &str) -> Vec<String> {
    let mut flags = Vec::new();
    for name in ["link".to_string(), format!("link.{os}")] {
        let Ok(text) = std::fs::read_to_string(folder.join(name)) else {
            continue;
        };
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or_default();
            flags.extend(line.split_whitespace().map(str::to_string));
        }
    }
    flags
}

/// Every directory in `folder` holding a header, and each named `include`, which a header's
/// `#include <cui/cui.h>` names from: those first, then the rest, each in path order.
/// `build/` and hidden directories aren't looked in.
pub(crate) fn header_dirs(folder: &Path) -> Vec<PathBuf> {
    let mut includes = Vec::new();
    let mut rest = Vec::new();
    let mut todo = vec![folder.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut has_header = false;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let hidden = name.to_string_lossy().starts_with('.');
            if path.is_dir() {
                if !hidden && !(dir == folder && name == BUILD) {
                    todo.push(path);
                }
            } else if path.extension().is_some_and(|e| e == HEADER_EXTENSION) {
                has_header = true;
            }
        }
        if dir.file_name().is_some_and(|n| n == "include") {
            includes.push(dir);
        } else if has_header {
            rest.push(dir);
        }
    }
    includes.sort();
    rest.sort();
    includes.extend(rest);
    includes
}

/// `<name>.h` in `folder`, wherever: the one nearest its top, of those as near, the first
/// in path order.
pub(crate) fn header(folder: &Path, header: &str) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = header_dirs(folder)
        .into_iter()
        .map(|dir| dir.join(header))
        .filter(|path| path.is_file())
        .collect();
    found.sort_by_key(|path| (path.components().count(), path.clone()));
    found.into_iter().next()
}

/// The command that builds a C library folder: `som build`, which makes it of the C code the package says.
pub(crate) fn build_command(folder: &Path) -> Option<String> {
    is_extern(folder).then(|| "som build".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("som-extern-dir-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_folder_with_no_link_file_adds_nothing() {
        assert_eq!(link_flags(&folder("none"), "linux"), Vec::<String>::new());
    }

    #[test]
    fn the_link_file_and_the_one_for_the_system_are_read() {
        let dir = folder("both");
        std::fs::write(dir.join("link"), "-lm # the maths\n-lpthread\n").unwrap();
        std::fs::write(dir.join("link.linux"), "# the C++ runtime\n-lstdc++\n").unwrap();
        std::fs::write(dir.join("link.macos"), "-lc++\n").unwrap();
        assert_eq!(link_flags(&dir, "linux"), ["-lm", "-lpthread", "-lstdc++"]);
        assert_eq!(link_flags(&dir, "macos"), ["-lm", "-lpthread", "-lc++"]);
        assert_eq!(link_flags(&dir, "windows"), ["-lm", "-lpthread"]);
    }

    #[test]
    fn several_flags_on_one_line_are_each_a_word() {
        let dir = folder("words");
        std::fs::write(dir.join("link"), "-L/opt/lib   -lfoo\n\n").unwrap();
        assert_eq!(link_flags(&dir, "linux"), ["-L/opt/lib", "-lfoo"]);
    }
}
