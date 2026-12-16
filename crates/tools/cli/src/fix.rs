//! `som check --fix`: the fixes of what checking says, written into the files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use som_base::{Diagnostic, Fix, msg};

use crate::ui;

/// Writes the fix of each of `shown` that has exactly one, in the files of the program at
/// `path`, then shows the rest: those with none or several to choose from, in another
/// package's files, in a file changed since it was read, or overlapping a fix made already
/// (fixed by checking again).
pub(crate) fn apply(shown: Vec<Diagnostic>, path: &Path) {
    let within = own_folder(path);
    let mut files: HashMap<PathBuf, File> = HashMap::new();
    let mut left = Vec::new();
    let mut fixed = 0;
    for diagnostic in shown {
        match &diagnostic.fixes[..] {
            [fix] if take(fix, &within, &mut files) => fixed += 1,
            _ => left.push(diagnostic),
        }
    }
    let mut written = 0;
    for (path, file) in &mut files {
        if file.edits.is_empty() {
            continue;
        }
        file.edits.sort_by_key(|&(start, end, _)| std::cmp::Reverse((start, end)));
        let mut text = file.text.clone();
        for (start, end, new) in &file.edits {
            text.replace_range(*start..*end, new);
        }
        match std::fs::write(path, text) {
            Ok(()) => written += 1,
            Err(e) => ui::error(msg![
                "could not write ",
                som_base::message::path(path.display()),
                format!(": {e}")
            ]),
        }
    }
    for diagnostic in &left {
        ui::diagnostic(diagnostic);
    }
    if fixed > 0 {
        let count = |n: usize, what: &str| match n {
            1 => format!("1 {what}"),
            n => format!("{n} {what}s"),
        };
        ui::success("fixed", msg![count(fixed, "suggestion"), " in ", count(written, "file")]);
    }
}

/// A file being fixed: as it was read, and the edits to it so far, each a range of bytes and
/// what goes there.
struct File {
    text: String,
    edits: Vec<(usize, usize, String)>,
}

/// Takes `fix` into `files` if every edit of it is in a file under `within` that's as it was
/// read, and none overlaps an edit taken already. The same fix twice is taken once.
fn take(fix: &Fix, within: &Path, files: &mut HashMap<PathBuf, File>) -> bool {
    let mut edits: Vec<(PathBuf, usize, usize, String)> = Vec::new();
    for (span, new) in &fix.edits {
        let Some(path) = span.source.path().and_then(|p| p.canonicalize().ok()) else {
            return false;
        };
        if !path.starts_with(within) {
            return false;
        }
        if !files.contains_key(&path) {
            match std::fs::read_to_string(&path) {
                Ok(text) if text == span.source.content() => {
                    files.insert(path.clone(), File { text, edits: Vec::new() });
                }
                _ => return false,
            }
        }
        let start = span.start_offset;
        edits.push((path, start, start + span.length, new.clone()));
    }
    let taken = |path: &PathBuf, start: usize, end: usize, new: &str| {
        files[path].edits.iter().any(|(s, e, n)| (*s, *e, n.as_str()) == (start, end, new))
    };
    if edits.iter().all(|(p, s, e, n)| taken(p, *s, *e, n)) {
        return true;
    }
    // Ranges that share a byte, or an insertion inside or at an end of another's.
    let overlaps = |path: &PathBuf, start: usize, end: usize| {
        files[path].edits.iter().any(|&(s, e, _)| {
            (start < e && s < end) || ((start == end || s == e) && s <= end && start <= e)
        })
    };
    if edits.iter().any(|(p, s, e, _)| overlaps(p, *s, *e)) {
        return false;
    }
    for (path, start, end, new) in edits {
        files.get_mut(&path).expect("read above").edits.push((start, end, new));
    }
    true
}

/// The folder of the program at `path`, whose files are its own: not another package's,
/// nor the standard library's.
fn own_folder(path: &Path) -> PathBuf {
    let root = som_driver::program_root(path);
    let folder = match root.is_dir() {
        true => root,
        false => root.parent().map(Path::to_path_buf).unwrap_or_default(),
    };
    folder.canonicalize().unwrap_or(folder)
}
