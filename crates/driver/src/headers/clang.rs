use serde_json::Value;
use std::path::Path;
use std::process::Output;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::include_dirs;
use crate::toolchain::Toolchain;

/// The header's syntax tree, as clang's JSON.
pub(super) fn syntax_tree(
    header: &Path,
    root: &Path,
    toolchain: &Toolchain,
) -> Result<Value, String> {
    let (compiler, output) = run(
        &["-Xclang", "-ast-dump=json", "-fsyntax-only", "-x", "c"],
        header,
        root,
        toolchain,
    );
    let output = output.map_err(|e| format!("could not run `{compiler}`: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let first = stderr
            .lines()
            .find(|l| l.contains("error"))
            .unwrap_or("it reported errors");
        return Err(format!("clang could not read it: {}", first.trim()));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("could not read clang's output: {e}"))
}

/// What each of `macros`, defined by the header, works out to: each with its definition in
/// a probe file, `__auto_type som_probe_NAME = NAME;`, as clang's syntax tree. One clang
/// can't read is left out.
pub(super) fn probe(
    header: &Path,
    macros: &[String],
    root: &Path,
    toolchain: &Toolchain,
) -> Vec<(String, Value)> {
    if macros.is_empty() {
        return Vec::new();
    }
    let stem = header
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("header");
    // A name of its own for each probe: threads of one process (the LSP's, the corpus's) probe
    // the same header at once, and one removing another's file leaves it with no values.
    static PROBES: AtomicUsize = AtomicUsize::new(0);
    let n = PROBES.fetch_add(1, Ordering::Relaxed);
    let file = std::env::temp_dir().join(format!("som-probe-{}-{n}-{stem}.c", std::process::id()));
    // The probe is in another directory, which a relative path would be looked for from.
    let header = std::path::absolute(header).unwrap_or_else(|_| header.to_path_buf());
    let mut text = format!("#include \"{}\"\n", header.display());
    for name in macros {
        text.push_str(&format!("__auto_type {PROBE}{name} = {name};\n"));
    }
    if std::fs::write(&file, text).is_err() {
        return Vec::new();
    }
    // Some won't be values: clang says so, and still gives the rest.
    let (_, output) = run(
        &[
            "-Xclang",
            "-ast-dump=json",
            "-fsyntax-only",
            "-x",
            "c",
            "-Wno-everything",
            "-ferror-limit=0",
        ],
        &file,
        root,
        toolchain,
    );
    let _ = std::fs::remove_file(&file);
    let Some(json) = output
        .ok()
        .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
    else {
        return Vec::new();
    };
    let decls = json["inner"].as_array().cloned().unwrap_or_default();
    decls
        .into_iter()
        .filter(|d| d["kind"] == "VarDecl")
        .filter_map(|d| {
            let name = d["name"].as_str()?.strip_prefix(PROBE)?.to_string();
            Some((name, d))
        })
        .collect()
}

/// What a probe's variables are called, before the macro's name.
const PROBE: &str = "som_probe_";

/// The header after the preprocessor, keeping its `#define`s (`-E -dD`), which say what
/// each name stands for, and lines saying which file each is in.
pub(super) fn preprocessed(header: &Path, root: &Path, toolchain: &Toolchain) -> Option<String> {
    let (_, output) = run(&["-E", "-dD", "-x", "c"], header, root, toolchain);
    let output = output.ok()?;
    (output.status.success()).then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs the C compiler on `header`. The header's own `#include <…>`s are looked for
/// where the header was: `gc.h` includes `<gc/gc.h>`.
fn run(
    args: &[&str],
    header: &Path,
    root: &Path,
    toolchain: &Toolchain,
) -> (String, std::io::Result<Output>) {
    // A library's own folder, `.build/extern/stb`: every directory in it with a header, first.
    let own = crate::extern_dir::containing(header)
        .map(|folder| crate::extern_dir::header_dirs(&folder))
        .unwrap_or_default();
    let output = toolchain
        .header_command()
        .args(args)
        .args(
            own.iter()
                .chain(&include_dirs(root, toolchain))
                .filter(|dir| dir.is_dir())
                .map(|dir| format!("-I{}", dir.display())),
        )
        .arg(header)
        .output();
    (toolchain.cc.clone(), output)
}
