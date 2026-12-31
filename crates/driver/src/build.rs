use som_base::message as m;
use som_base::{Diagnostic, msg};
use som_codegen::CodegenError;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::Checked;
use crate::toolchain;

#[derive(Debug)]
pub enum BuildError {
    Codegen(CodegenError),
    /// The program has no `main` yet: likely the first thing someone sees, in an empty file.
    /// `end` is where to start one: the end of the program's own file.
    NoMain {
        end: Option<som_base::Span>,
    },
    Io {
        path: PathBuf,
        message: String,
    },
    NoCompiler {
        compiler: String,
        message: String,
    },
    /// The linker couldn't put the compiled units together: a library that isn't there, say.
    LinkFailed {
        stderr: String,
    },
    /// The C compiler rejected the generated code. That's a bug in codegen.
    CompilerFailed {
        stderr: String,
        c_file: PathBuf,
    },
}

impl BuildError {
    pub fn to_diagnostic(&self) -> Diagnostic {
        match self {
            BuildError::Codegen(e) => Diagnostic::error(e.to_string()),
            BuildError::NoMain { end } => no_main(end.as_ref()),
            BuildError::Io { path, message } => Diagnostic::error(msg![
                "can't write ",
                m::path(path.display()),
                format!(": {message}")
            ]),
            BuildError::NoCompiler { compiler, message } => Diagnostic::error(msg![
                "can't run the C compiler ",
                m::command(compiler),
                format!(": {message}")
            ])
            .with_advice(msg![
                "install zig, which som uses when it's there (",
                m::command("brew install zig"),
                ", or ziglang.org), or another C compiler (on macOS: ",
                m::command("xcode-select --install"),
                "), or name one with ",
                m::command("--cc"),
                " or ",
                m::command(toolchain::C_COMPILER_VAR),
            ]),
            BuildError::LinkFailed { stderr } => {
                let mut diagnostic = Diagnostic::error("the linker failed");
                diagnostic.trace = stderr.trim().lines().map(str::to_string).collect();
                diagnostic
            }
            BuildError::CompilerFailed { stderr, c_file } => {
                let mut diagnostic =
                    Diagnostic::error("the C compiler rejected the generated code");
                diagnostic.trace = stderr.trim().lines().map(str::to_string).collect();
                diagnostic
                    .with_reason(msg![
                        "the generated C is kept at ",
                        m::path(c_file.display())
                    ])
                    .with_reason("this is a bug in the som compiler")
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    /// Called with the C compiler command line before it runs, to show it.
    pub on_command: Option<fn(&str)>,
    /// How much the C compiler optimizes.
    pub opt_level: toolchain::OptLevel,
}

pub fn emit_c(checked: &Checked) -> Result<String, BuildError> {
    let profiling = checked.toolchain.profiling;
    let mut c =
        som_codegen::emit_c_with(&checked.mir, profiling, checked.toolchain.stack).map_err(|e| codegen_error(checked, e))?;
    // For the web, what its structs are like, for its JavaScript modules to read them: as
    // JSON, from the function it exports as `som_layout` (see `som.js`).
    if checked.toolchain.target.os() == toolchain::Os::Web {
        let layouts = som_comptime::struct_layouts(&checked.mir);
        c.push_str(&format!(
            "\n__attribute__((export_name(\"{LAYOUT_EXPORT}\"))) const char *som_layout(void) {{ return {:?}; }}\n",
            layouts
        ));
    }
    Ok(c)
}

/// What `e`, from code generation, is as a build error.
pub(crate) fn codegen_error(checked: &Checked, e: CodegenError) -> BuildError {
    match e {
        CodegenError::NoEntryPoint => BuildError::NoMain {
            end: program_file(checked).map(|file| {
                let end = file.content().len();
                som_base::Span::from_range(end..end, file)
            }),
        },
    }
}

/// What a program built for the web exports to say what its structs are like.
const LAYOUT_EXPORT: &str = "som_layout";

/// Where the program's `main` would go: its `main.som`, or its first file.
fn program_file(checked: &Checked) -> Option<std::sync::Arc<som_base::Source>> {
    let root = checked.ast.modules.iter().find(|m| m.name.is_empty())?;
    let named_main = root.files.iter().find(|f| {
        Path::new(f.identifier())
            .file_name()
            .and_then(|n| n.to_str())
            == Some(toolchain::MAIN_FILE)
    });
    named_main.or(root.files.first()).cloned()
}

/// A welcome, rather than only an error: a program with no `main` is most likely someone's
/// very first, so it says how a program starts, and offers a first line.
fn no_main(end: Option<&som_base::Span>) -> Diagnostic {
    let file = end
        .and_then(|at| Path::new(at.source.identifier()).file_name())
        .map(|name| m::code(name.to_string_lossy()));
    let d = Diagnostic::error(msg!["the program has no entrypoint"])
        .with_advice(msg!["welcome to som!"])
        .with_advice(msg![
            "to get started, write your first lines in ",
            file.unwrap_or_else(|| "a `.som` file".into()),
            ", like ",
            m::code("println(\"Hello, world!\");")
        ])
        .with_advice("")
        .with_advice(msg!["happy hacking :)"]);
    let Some(at) = end else {
        return d;
    };
    let content = at.source.content();
    let lead = if content.trim().is_empty() || content.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let gap = if content.trim().is_empty() { "" } else { "\n" };
    d.with_fix(som_base::Fix {
        title: msg!["print a ", m::code("\"Hello, world!\"")],
        edits: vec![(
            at.clone(),
            format!("{lead}{gap}use som::io;\n\nprintln(\"Hello, world!\");\n"),
        )],
    })
}

/// Compiles a checked program to an executable at `output`, with the toolchain it was
/// checked for, and returns where it went: `output.exe` for Windows. The generated C goes
/// to a temporary file, which is kept only if the C compiler rejects it.
pub fn build(
    checked: &Checked,
    output: &Path,
    options: &BuildOptions,
) -> Result<PathBuf, BuildError> {
    if let Some(units) = crate::units::wanted(checked) {
        return crate::units::build(checked, units, output, options);
    }
    let c = crate::timings::time_in(Some("C"), "emit", || emit_c(checked))?;
    build_c(checked, c, output, options)
}

/// [`build`], with the program cut into `units` C files that are compiled at once and kept
/// for the next build, whatever its size: a large one is built that way anyway. Not for
/// the web, or with `--profile`, which want one.
pub fn build_units(
    checked: &Checked,
    units: usize,
    output: &Path,
    options: &BuildOptions,
) -> Result<PathBuf, BuildError> {
    crate::units::build(checked, units, output, options)
}

/// [`build`], from the C that [`emit_c`] gave for `checked`.
pub fn build_c(
    checked: &Checked,
    c: String,
    output: &Path,
    options: &BuildOptions,
) -> Result<PathBuf, BuildError> {
    // Unique per build: several builds can run at once in one process, like the corpus tests.
    static BUILDS: AtomicUsize = AtomicUsize::new(0);
    let n = BUILDS.fetch_add(1, Ordering::Relaxed);
    let stem = output
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("program");
    let c_file = std::env::temp_dir().join(format!("som-{}-{n}-{stem}.c", std::process::id()));
    std::fs::write(&c_file, c).map_err(|e| BuildError::Io {
        path: c_file.clone(),
        message: e.to_string(),
    })?;

    let toolchain = &checked.toolchain;
    let compiler = toolchain.cc.clone();
    let output = toolchain.target.executable(output);
    let mut cmd = toolchain.c_command();
    cmd.args(toolchain::C_FLAGS)
        .arg(options.opt_level.flag())
        .arg("-o")
        .arg(&output)
        .arg(&c_file);
    cmd.args(link_arguments(checked));

    if let Some(show) = options.on_command {
        let words = std::iter::once(cmd.get_program()).chain(cmd.get_args());
        let words: Vec<String> = words.map(|a| a.to_string_lossy().into_owned()).collect();
        show(&words.join(" "));
    }
    let result = crate::timings::time_in(Some("C"), "compile", || cmd.output()).map_err(|e| {
        BuildError::NoCompiler {
            compiler: compiler.clone(),
            message: e.to_string(),
        }
    })?;
    if !result.status.success() {
        return Err(BuildError::CompilerFailed {
            stderr: String::from_utf8_lossy(&result.stderr).into_owned(),
            c_file,
        });
    }
    let _ = std::fs::remove_file(&c_file);
    copy_modules(checked, &output)?;
    Ok(output)
}

/// What the linker is given besides the program's own code: the libraries, what their folders
/// say to link besides them (`-lstdc++`), once each, and what the target and `@weak` need.
pub(crate) fn link_arguments(checked: &Checked) -> Vec<String> {
    let toolchain = &checked.toolchain;
    // The exact files that were checked, rather than letting the linker search. JavaScript
    // modules aren't linked: they go beside the program.
    let libraries = checked.libraries.iter().filter(|l| !is_js(l));
    let mut args: Vec<String> = libraries
        .clone()
        .map(|l| l.to_string_lossy().into_owned())
        .collect();
    let os = match toolchain.target.os() {
        toolchain::Os::Linux => "linux",
        toolchain::Os::MacOs => "macos",
        toolchain::Os::Windows => "windows",
        toolchain::Os::Web => "web",
    };
    let mut also: Vec<String> = Vec::new();
    for library in libraries {
        let Some(folder) = crate::extern_dir::containing(library) else {
            continue;
        };
        let folder = crate::extern_dir::made_in(&folder, &toolchain.target);
        for flag in crate::extern_dir::link_flags(&folder, os) {
            if !also.contains(&flag) {
                also.push(flag);
            }
        }
    }
    args.extend(also);
    args.extend(toolchain.target.link_flags().iter().map(|f| f.to_string()));
    let mut weak: Vec<String> = som_codegen::weak_symbols(&checked.mir)
        .into_iter()
        .collect();
    weak.sort();
    args.extend(toolchain.weak_link_flags(&weak));
    args
}

/// Copies the JavaScript modules the program uses beside it, where its page loads them from.
pub(crate) fn copy_modules(checked: &Checked, output: &Path) -> Result<(), BuildError> {
    let dir = output.parent().unwrap_or(Path::new("."));
    for module in checked.libraries.iter().filter(|l| is_js(l)) {
        let to = dir.join(module.file_name().unwrap_or_default());
        std::fs::copy(module, &to).map_err(|e| BuildError::Io {
            path: to.clone(),
            message: e.to_string(),
        })?;
    }
    Ok(())
}

/// Whether library file `path` is a JavaScript module.
fn is_js(path: &Path) -> bool {
    (path.file_name().and_then(|n| n.to_str())).is_some_and(som_lang::is_js_module)
}

/// Runs a built program, making the libraries it was linked against findable.
pub fn run(checked: &Checked, executable: &Path, args: &[String]) -> std::io::Result<ExitStatus> {
    command(checked, executable, args).status()
}

/// The page that runs a program built for the web in a browser, and the script it runs it
/// with.
const PAGE: &str = include_str!("web/index.html");
const SOM_JS: &str = include_str!("web/som.js");

/// Writes the page that runs `wasm` in a browser beside it: `index.html` and `som.js`. The
/// folder can then be put on any web server as it is. Gives the page's path.
pub fn web_page(wasm: &Path) -> std::io::Result<PathBuf> {
    let dir = wasm.parent().unwrap_or(Path::new("."));
    let file = wasm.file_name().unwrap_or_default().to_string_lossy();
    let name = wasm.file_stem().unwrap_or_default().to_string_lossy();
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('\'', "&#39;")
    };
    let page = PAGE
        .replace("{name}", &escape(&name))
        .replace("{wasm}", &escape(&file));
    let index = dir.join("index.html");
    std::fs::write(&index, page)?;
    std::fs::write(dir.join("som.js"), SOM_JS)?;
    Ok(index)
}

/// Where a program built with `--profile` writes its trace, and what it's called by default.
const PROFILE_TRACE_VAR: &str = "SOM_PROFILE_TRACE";
const PROFILE_TRACE_FILE: &str = "profile.json";
/// Where it writes what it measured, for `som run` to show, rather than printing it.
const PROFILE_REPORT_VAR: &str = "SOM_PROFILE_REPORT";
const PROFILE_REPORT_FILE: &str = "profile.tsv";

/// Where a program built with `--profile`, run by [`command`], writes what it measured: read
/// with [`crate::profile::Profile::read`].
pub fn profile_report(checked: &Checked, executable: &Path) -> PathBuf {
    profile_trace(checked, executable).with_file_name(PROFILE_REPORT_FILE)
}

/// Where a profiled program writes its trace: its `.build/`, which `som run` keeps, unlike
/// the folder it builds in.
fn profile_trace(checked: &Checked, executable: &Path) -> PathBuf {
    let program = program_file(checked);
    let dir = program
        .as_ref()
        .and_then(|file| Path::new(file.identifier()).parent());
    match dir {
        Some(dir) => {
            let build = toolchain::build_dir(dir, &checked.toolchain.target);
            let _ = std::fs::create_dir_all(&build);
            build.join(PROFILE_TRACE_FILE)
        }
        None => executable.with_file_name(PROFILE_TRACE_FILE),
    }
}

/// What runs a program built for the web outside a browser.
pub const WASM_RUNNER: &str = "node";

/// The environment variable `som test --filter` sets: the tests run are those with it in their name (`std/testing.som`).
pub const TEST_FILTER_VAR: &str = "SOM_TEST_FILTER";

/// The environment variable `som test --exact` sets: only the test with all of that as its name is run.
pub const TEST_EXACT_VAR: &str = "SOM_TEST_EXACT";

/// The environment variable that says which program to start for each test (`std/testing.som`), rather than fork.
const TEST_PROGRAM_VAR: &str = "SOM_TEST_PROGRAM";

/// The script node runs it with.
const RUN_WASI: &str = include_str!("run_wasi.mjs");

/// The command that runs `executable` with `args`, finding the libraries it was linked with.
/// One built for the web is run by node.
pub fn command(checked: &Checked, executable: &Path, args: &[String]) -> Command {
    if checked.toolchain.target.os() == toolchain::Os::Web {
        let mut cmd = Command::new(WASM_RUNNER);
        cmd.args([
            "--no-warnings",
            "--experimental-wasm-jspi",
            "--input-type=module",
            "-e",
            RUN_WASI,
            "--",
        ])
        .arg(executable)
        .args(args);
        return cmd;
    }
    let mut cmd = Command::new(executable);
    cmd.args(args);
    // Metal's compiler answers no process that was only forked, as a test's is.
    if checked.toolchain.target.os() == toolchain::Os::MacOs && !checked.libraries.is_empty() {
        cmd.env(TEST_PROGRAM_VAR, executable);
    }
    // A profiled program's trace goes beside it, in `.build/`, not where it's run from.
    if checked.toolchain.profiling && std::env::var_os(PROFILE_TRACE_VAR).is_none() {
        cmd.env(PROFILE_TRACE_VAR, profile_trace(checked, executable));
    }
    if checked.toolchain.profiling {
        cmd.env(PROFILE_REPORT_VAR, profile_report(checked, executable));
    }
    let dirs: Vec<PathBuf> = checked
        .libraries
        .iter()
        .filter_map(|lib| lib.parent().map(Path::to_path_buf))
        .collect();
    if !dirs.is_empty() {
        let target = &checked.toolchain.target;
        let var = target.library_path_var();
        let mut dirs = dirs;
        // What's already there still has to be found: everything else through `PATH` on
        // Windows, and libraries loaded while running, like Vulkan for wgpu, elsewhere.
        if let Some(existing) = std::env::var_os(var) {
            dirs.extend(std::env::split_paths(&existing));
        }
        let joined = std::env::join_paths(&dirs).unwrap_or_default();
        cmd.env(var, joined);
    }
    cmd
}
