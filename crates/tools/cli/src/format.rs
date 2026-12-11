//! `som format`: lays out `.som` files the one way, in place, or with `--check`, only says which
//! aren't.

use som_base::{Diagnostic, message, msg};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::ui;

pub fn run(paths: &[PathBuf], check: bool) -> ExitCode {
    let mut files = Vec::new();
    for path in paths {
        if !path.exists() {
            ui::error(msg![message::code(path.display().to_string()), " doesn't exist"]);
            return ExitCode::FAILURE;
        }
        walk(path, &mut files);
    }
    let options = som_fmt::Options::default();
    let (mut changed, mut failed) = (0usize, 0usize);
    for file in &files {
        let shown = message::code(file.display().to_string());
        let Ok(source) = std::fs::read_to_string(file) else {
            ui::error(msg!["can't read ", shown]);
            failed += 1;
            continue;
        };
        let laid_out = match som_fmt::format(&source, &options) {
            Ok(text) => text,
            Err(som_fmt::Error::Parse { first, .. }) => {
                ui::diagnostic(
                    &Diagnostic::warning(msg!["left ", shown, " as it is: it doesn't parse"])
                        .with_hint(first),
                );
                failed += 1;
                continue;
            }
            Err(e) => {
                ui::error(msg!["left ", shown, " as it is: ", e.to_string()]);
                failed += 1;
                continue;
            }
        };
        if laid_out == source {
            continue;
        }
        changed += 1;
        if check {
            ui::diagnostic(&Diagnostic::warning(msg![shown, " isn't laid out"]));
        } else if std::fs::write(file, laid_out).is_err() {
            ui::error(msg!["can't write ", shown]);
            failed += 1;
        }
    }
    let files_text = |n: usize| if n == 1 { "1 file".to_string() } else { format!("{n} files") };
    match check {
        true if changed > 0 => {
            ui::error(msg![
                files_text(changed),
                " of ",
                files_text(files.len()),
                " would change: run ",
                message::code("som format")
            ]);
        }
        true => ui::success("checked", msg![files_text(files.len()), ", all laid out"]),
        false => ui::success(
            "formatted",
            msg![files_text(changed), " changed, of ", files_text(files.len())],
        ),
    }
    match changed > 0 && check || failed > 0 {
        true => ExitCode::FAILURE,
        false => ExitCode::SUCCESS,
    }
}

/// The `.som` files at `path`: it, or those in it and its folders, but for what's built
/// (`.build`, `target`) and hidden.
fn walk(path: &Path, files: &mut Vec<PathBuf>) {
    if path.is_file() {
        files.push(path.to_path_buf());
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    entries.sort();
    for entry in entries {
        let name = entry.file_name().map(|n| n.to_string_lossy().into_owned());
        let skipped = name.as_deref().is_some_and(|n| n.starts_with('.') || n == "target");
        if entry.is_dir() && !skipped {
            walk(&entry, files);
        } else if entry.extension().is_some_and(|e| e == "som") {
            files.push(entry);
        }
    }
}
