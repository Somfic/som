mod fix;
mod format;
mod hot;
mod plan;
mod profile;
mod progress;
mod serve;
mod ui;
mod watch;

use clap::builder::styling::{Color, RgbColor, Style, Styles};
use clap::builder::{EnumValueParser, PossibleValue, TypedValueParser};
use clap::{Args, Parser, Subcommand, ValueEnum};
use som_base::diagnostics::{BLUE, MAUVE, PEACH, RED, Rgb, SUBTEXT0, TEAL, YELLOW};
use som_base::message;
use som_base::message::Message;
use som_base::{Diagnostic, msg};
use som_driver::incremental::{Incremental, NotBuilt};
use som_driver::toolchain::{self, C_COMPILER_VAR, OptLevel, Target, Toolchain, Triple};
use som_driver::{BuildOptions, Checked, Error, Failed, Options};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::LazyLock;

#[derive(Parser)]
#[command(name = "som", version, about = "The som compiler", styles = STYLES)]
#[command(
    after_help = "A <PATH> is a .som file, or a directory of them: the current one if left out."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

/// The diagnostics' palette, in the same roles: keywords for headers, function names for
/// commands and flags, types for placeholders (in italics, to set them apart from literal
/// text).
const STYLES: Styles = Styles::styled()
    .header(color(MAUVE).bold())
    .usage(color(MAUVE).bold())
    .literal(color(BLUE))
    .placeholder(color(YELLOW).italic())
    .error(color(RED).bold())
    .valid(color(TEAL))
    .invalid(color(PEACH))
    .context(color(SUBTEXT0))
    .context_value(color(PEACH));

const fn color(rgb: Rgb) -> Style {
    Style::new().fg_color(Some(Color::Rgb(RgbColor(rgb.0, rgb.1, rgb.2))))
}

// `--help` lists the subcommands in this order.
#[derive(Subcommand)]
enum Command {
    /// Compile a program and run it, exiting with its exit code. One for the web
    /// (`--target web`) runs in a browser: its page is served on this machine, and opened
    Run {
        /// The program: a .som file, or a directory of them
        #[arg(default_value = ".")]
        path: PathBuf,
        #[command(flatten)]
        build: BuildArgs,
        /// Swap each shader in as it's saved, while the program runs: one whose uniforms,
        /// inputs or outputs changed, and the code the CPU runs, need it run again
        #[arg(long)]
        hot: bool,
        /// Arguments for the program, after `--`
        #[arg(last = true, value_name = "ARGS")]
        args: Vec<String>,
    },
    /// Run a program's `@test` functions, each in a process of its own
    Test {
        /// The program: a .som file, or a directory of them
        #[arg(default_value = ".")]
        path: PathBuf,
        #[command(flatten)]
        build: BuildArgs,
        /// Run only the tests whose name has this in it
        #[arg(short, long, value_name = "NAME")]
        filter: Option<String>,
        /// Run only the test with exactly the `--filter`'s name, `som::net::connects`
        #[arg(long, requires = "filter")]
        exact: bool,
    },
    /// Compile a program to an executable
    Build {
        /// The program: a .som file, or a directory of them
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Where to write the executable [default: .build/<NAME> next to the program, .build/<TRIPLE>/<NAME> for another system]
        #[arg(short, long, value_name = "FILE")]
        output: Option<PathBuf>,
        /// Build it again each time a file of it is saved, compiling only what changed
        #[arg(short, long)]
        watch: bool,
        #[command(flatten)]
        build: BuildArgs,
    },
    /// Check a program for errors without compiling it: only the C code of its packages is, if it changed
    Check {
        /// The program: a .som file, or a directory of them
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Apply the suggested fixes: each one of what it says that has a single fix, in the
        /// program's own files, hints only with `--hints`. What's left is shown
        #[arg(long)]
        fix: bool,
        #[command(flatten)]
        trust: TrustArgs,
        #[command(flatten)]
        check: CheckArgs,
    },
    /// Prints the public API of the program or package. `save` saves it, and `check` compares it with what was saved
    #[command(args_conflicts_with_subcommands = true)]
    Api {
        /// The package: a .som file, or a directory of them
        path: Option<PathBuf>,
        #[command(flatten)]
        args: CheckArgs,
        #[command(subcommand)]
        command: Option<ApiCommand>,
    },
    /// Prints what the package's `@package.som` says it is: its name, what it's about, and
    /// the packages it uses, a git one with the commit `@package.lock` says. `update` fetches
    /// them anew, and `system` lists the C libraries to install
    #[command(args_conflicts_with_subcommands = true)]
    Package {
        /// The package's folder
        path: Option<PathBuf>,
        #[command(flatten)]
        args: CheckArgs,
        #[command(subcommand)]
        command: Option<PackageCommand>,
    },
    /// Versions and changelogs, worked out from what changed in what a program lets others use
    /// since `som api save` saved it
    Release {
        #[command(subcommand)]
        command: ReleaseCommand,
    },
    /// Lay out .som files the one way, in place: indented, spaced, and with lines broken and
    /// joined to fit 120 characters. Files that don't parse are left as they are
    Format {
        /// Files, or directories of them [default: the current directory]
        #[arg(default_value = ".")]
        paths: Vec<PathBuf>,
        /// Change nothing; fail if any file isn't laid out
        #[arg(long)]
        check: bool,
    },
    /// Start the language server, for editors (speaks LSP over stdin and stdout)
    Lsp {
        /// Accepted because editors pass it; stdin and stdout are the only transport
        #[arg(long, hide = true)]
        stdio: bool,
    },
    /// Regenerate the standard library's C library declarations for every system, with a
    /// C compiler that can compile for all of them. Only in debug builds: it's for working
    /// on som, and writes into the standard library.
    #[cfg(debug_assertions)]
    #[command(hide = true)]
    GenerateLibc {
        #[arg(long, env = C_COMPILER_VAR, default_value = toolchain::ZIG_C_COMPILER, value_name = "PATH")]
        cc: String,
    },
}

/// What's run besides som: the C code of the program's packages, and their commands.
#[derive(Args)]
struct TrustArgs {
    /// Trust the C code and commands of the program's packages, which are run to build it. You're asked again
    /// only when they change
    #[arg(long)]
    trust: bool,

    /// Show the C code and commands of the program's packages, and do nothing
    #[arg(long, conflicts_with = "trust")]
    plan: bool,
}

#[derive(Args)]
struct BuildArgs {
    #[command(flatten)]
    check: CheckArgs,
    /// Print the C compiler command before running it
    #[arg(short, long)]
    verbose: bool,

    #[command(flatten)]
    trust: TrustArgs,

    /// How much the C compiler optimizes: 0 (none), 1, 2, 3 (most), s (small), z (smallest)
    #[arg(
        short = 'O',
        long = "optimization",
        value_name = "LEVEL",
        default_value = "1"
    )]
    optimization: OptLevelArg,
}

/// An `-O` level, as the C compiler's flags name them.
#[derive(Clone, Copy)]
struct OptLevelArg(OptLevel);

impl ValueEnum for OptLevelArg {
    fn value_variants<'a>() -> &'a [Self] {
        static ALL: LazyLock<Vec<OptLevelArg>> =
            LazyLock::new(|| OptLevel::ALL.into_iter().map(OptLevelArg).collect());
        &ALL
    }

    fn to_possible_value(&self) -> Option<PossibleValue> {
        Some(PossibleValue::new(self.0.name()))
    }
}

/// What `som api` and `som release` work on: a program, and where its API was saved.
#[derive(Args)]
struct ApiArgs {
    /// The package: a .som file, or a directory of them
    #[arg(default_value = ".")]
    path: PathBuf,
    /// Where its API is saved [default: `api.txt` in PATH, beside it for a file]
    #[arg(long, value_name = "FILE")]
    file: Option<PathBuf>,
    #[command(flatten)]
    args: CheckArgs,
}

impl ApiArgs {
    fn saved(&self) -> PathBuf {
        (self.file.clone()).unwrap_or_else(|| api_file(&self.path))
    }

    /// The directory the program is in, for asking git about it.
    fn dir(&self) -> PathBuf {
        match self.path.is_dir() {
            true => self.path.clone(),
            false => match self.path.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
                _ => PathBuf::from("."),
            },
        }
    }
}

/// Compare with what was saved in a git ref, rather than in the file.
#[derive(Args)]
struct BaseArg {
    /// Compare with the API saved at git REF (`origin/main`) instead, as `git show` finds it
    #[arg(long, value_name = "REF", conflicts_with = "file")]
    base: Option<String>,
}

#[derive(Subcommand)]
enum ApiCommand {
    /// Save it, for `check` and `som release` to compare with. The version it says stays, and
    /// is 0.1.0 to begin with: `som release bump` is what changes it
    Save {
        #[command(flatten)]
        api: ApiArgs,
    },
    /// Fail, and say what changed, if it isn't what was saved
    Check {
        #[command(flatten)]
        api: ApiArgs,
        #[command(flatten)]
        base: BaseArg,
    },
}

#[derive(Subcommand)]
enum PackageCommand {
    /// Fetch the git packages the program uses anew, at the commit each tag or branch is at
    /// now, and say so in its `@package.lock`: all of them, or only those named
    Update {
        /// The packages to update, by name [default: every one]
        names: Vec<String>,
        /// The program's folder
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[command(flatten)]
        args: CheckArgs,
    },
    /// Print the C libraries that have to be installed for the package and those it uses, as
    /// Homebrew names them, one a line: `brew install $(som package system)`
    System {
        /// The package's folder
        #[arg(default_value = ".")]
        path: PathBuf,
        #[command(flatten)]
        args: CheckArgs,
    },
}

#[derive(Subcommand)]
enum ReleaseCommand {
    /// Print the version that was saved, and nothing else: `0.0.0` if nothing was. It only reads
    /// the saved file, so the program isn't compiled
    Version {
        #[command(flatten)]
        api: ApiArgs,
        #[command(flatten)]
        base: BaseArg,
    },
    /// Save it under the next version, and print that: major if anything was removed or changed,
    /// minor if only added to, else patch. With nothing saved yet, it's 0.1.0
    Bump {
        #[command(flatten)]
        api: ApiArgs,
        #[command(flatten)]
        base: BaseArg,
        /// Save it under VERSION instead of working one out
        #[arg(long, value_name = "VERSION", conflicts_with_all = ["from", "prerelease", "dry", "base"])]
        at: Option<String>,
        /// Bump VERSION instead of the one that was saved (`0.0.0` if it says none)
        #[arg(long, value_name = "VERSION")]
        from: Option<String>,
        /// Make it a prerelease: of the next version, `2.0.0-LABEL.1`, or if the saved one is
        /// a prerelease, the next of LABEL for the same version
        #[arg(long, value_name = "LABEL")]
        prerelease: Option<String>,
        /// Only print the version: save nothing. So does --base, which has nothing to save over
        #[arg(long)]
        dry: bool,
        /// Add BUILD as the version's build metadata, `1.2.4+BUILD`, which is never saved
        #[arg(long, value_name = "BUILD", requires = "dry")]
        build: Option<String>,
    },
    /// Print what changed since it was saved as markdown, for a changelog. Run it before `bump`,
    /// which saves what it compares with
    Changelog {
        #[command(flatten)]
        api: ApiArgs,
        #[command(flatten)]
        base: BaseArg,
    },
}

#[derive(Args, Clone)]
struct CheckArgs {
    /// Also show hints: what isn't wrong but could be better, like a call that isn't needed.
    /// With `--fix`, they're fixed too
    #[arg(long)]
    hints: bool,

    /// Time every function, and print where the time went when the program ends, with a
    /// trace of it for https://ui.perfetto.dev. `@if PROFILING { … }` is code for this alone.
    /// `--profile=<pattern>` times only the functions whose name holds it, whatever its case
    /// (`occlusion`, `Gpu::fill`), and only the shaders written in those count their loops, which
    /// is far faster to run: the frames and every GPU pass are timed either way
    #[arg(long, num_args = 0..=1, require_equals = true, default_missing_value = "", value_name = "PATTERN")]
    profile: Option<String>,

    /// Keep track of the calls going on, so a failure prints how the program got there, and
    /// `stack::here()` gives them. It takes time: code that's mostly calls is up to about twice as slow
    #[arg(long)]
    stack: bool,

    /// Check what the prover relied on as the program runs: each index it showed is inside, each
    /// `@require` at a call, each `@contract` at a return, each `+`, `-` and `*` it showed can't go
    /// past its type, each divisor it showed isn't 0. The program stops where one doesn't hold,
    /// which means the prover was wrong
    #[arg(long)]
    check_proofs: bool,

    /// Prove what's in a `@draft` too: what it would leave to be checked as the program runs is
    /// an error. A package's `@draft`s are left as they are
    #[arg(long)]
    strict: bool,

    /// Check the standard library and the program's libraries again, rather than reusing them as
    /// they were saved in `.build` (they're saved anew)
    #[arg(long)]
    no_cache: bool,

    /// Also look for libraries in DIR, before the system's directories (repeatable)
    #[arg(short = 'L', long = "library-path", value_name = "DIR")]
    library_dirs: Vec<PathBuf>,

    /// The C compiler, which also reads imported headers [default: `zig cc` if zig is
    /// installed, else `cc`]
    #[arg(long, env = C_COMPILER_VAR, value_name = "PATH")]
    cc: Option<String>,

    /// Compile for another system: repeat it for several, each built into
    /// `.build/<TRIPLE>/`.
    ///
    /// The C compiler has to be able to cross-compile: clang with `--sysroot`, or `zig cc`,
    /// which brings the C libraries of every system. Libraries installed here aren't
    /// looked in, only `-L` directories and the sysroot's.
    #[arg(long = "platform", value_name = "TRIPLE", alias = "target")]
    targets: Vec<TargetArg>,

    /// Where the target's headers and libraries are, given to the C compiler
    #[arg(long, value_name = "DIR", requires = "targets")]
    sysroot: Option<PathBuf>,

    /// Also write intermediate stages: tokens, ast, mir, c, wgsl.
    ///
    /// Each goes next to the output by default (`main.c`). Write `c=out.c` for
    /// another file, or `c=-` for standard output. Separate several with commas:
    /// `--emit ast,mir,c`.
    ///
    /// `wgsl` writes each shader asked for as the GPU gets it, a file
    /// each: `main.stripes.wgsl`. `wgsl=DIR` puts them in DIR; `wgsl=-` prints them all.
    #[arg(long, value_name = "STAGES", value_delimiter = ',', value_parser = EmitParser)]
    emit: Vec<Emit>,

    /// Built to have its shaders swapped while it runs: `som run --hot`.
    #[arg(skip)]
    hot: bool,

    /// Checked again by `som run --hot`, which wants only the shaders: not optimized.
    #[arg(skip)]
    no_optimize: bool,
}

/// A `--target`: one of the systems som can compile for, by name or another spelling.
#[derive(Clone, Copy)]
struct TargetArg(Triple);

impl ValueEnum for TargetArg {
    fn value_variants<'a>() -> &'a [Self] {
        static ALL: LazyLock<Vec<TargetArg>> =
            LazyLock::new(|| Triple::ALL.into_iter().map(TargetArg).collect());
        &ALL
    }

    fn to_possible_value(&self) -> Option<PossibleValue> {
        Some(PossibleValue::new(self.0.name()).aliases(self.0.aliases().iter().copied()))
    }
}

/// The systems to compile for: each `--target`, or the one som runs on.
fn targets(args: &CheckArgs) -> Vec<Target> {
    if args.targets.is_empty() {
        return vec![Target::host()];
    }
    let mut targets: Vec<Target> = Vec::new();
    for &TargetArg(triple) in &args.targets {
        let target = Target::new(Some(triple), args.sysroot.clone());
        if !targets.contains(&target) {
            targets.push(target);
        }
    }
    targets
}

/// `example`, or `example for x86_64-windows-gnu` when that's not the system som runs on.
fn program_for(path: &Path, target: &Target) -> Message {
    match target.triple() {
        Some(triple) => msg![
            message::path(path.display()),
            " for ",
            message::code(triple)
        ],
        None => msg![message::path(path.display())],
    }
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Stage {
    Tokens,
    Ast,
    Mir,
    C,
    Wgsl,
}

impl Stage {
    fn extension(self) -> &'static str {
        match self {
            Stage::Tokens => "tokens",
            Stage::Ast => "ast",
            Stage::Mir => "mir",
            Stage::C => "c",
            Stage::Wgsl => "wgsl",
        }
    }
}

/// A stage's output goes to standard output when written to this.
const STDOUT: &str = "-";

#[derive(Clone)]
struct Emit {
    stage: Stage,
    /// `None` for the default file.
    to: Option<PathBuf>,
}

/// Parses an `--emit`: a stage, `c`, or a stage and where it goes, `c=out.c`. Its possible
/// values are the stages, as an enum's are, for `--help`, completion and suggestions.
#[derive(Clone)]
struct EmitParser;

impl TypedValueParser for EmitParser {
    type Value = Emit;

    fn parse_ref(
        &self,
        cmd: &clap::Command,
        arg: Option<&clap::Arg>,
        value: &OsStr,
    ) -> Result<Emit, clap::Error> {
        let text = value.to_string_lossy();
        let (stage, to) = match text.split_once('=') {
            Some((stage, to)) => (stage, Some(PathBuf::from(to))),
            None => (&*text, None),
        };
        let stage = EnumValueParser::<Stage>::new().parse_ref(cmd, arg, OsStr::new(stage))?;
        Ok(Emit { stage, to })
    }

    fn possible_values(&self) -> Option<Box<dyn Iterator<Item = PossibleValue> + '_>> {
        let stages = Stage::value_variants().iter();
        Some(Box::new(stages.filter_map(ValueEnum::to_possible_value)))
    }
}

/// With several targets, each writes its own files: an `--emit` to a named one can't be
/// for all of them.
fn emits_apart(args: &CheckArgs, targets: &[Target]) -> bool {
    let named =
        (args.emit.iter()).find_map(|e| e.to.as_ref().filter(|to| to.as_os_str() != STDOUT));
    let Some(named) = named.filter(|_| targets.len() > 1) else {
        return true;
    };
    ui::error(msg![
        message::command("--emit"),
        " writes ",
        message::path(named.display()),
        ", which each target would overwrite; without a file, each goes next to its executable"
    ]);
    false
}

/// Has glibc's allocator ask the system for memory in steps of 64 MB for each thread, and keep it. By
/// default it's 128 kB: threads that read a program's packages side by side then spend most of
/// their time waiting for each other to be given more.
fn take_memory_in_big_steps() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn mallopt(param: i32, value: i32) -> i32;
        }
        const M_TRIM_THRESHOLD: i32 = -1;
        const M_TOP_PAD: i32 = -2;
        const M_MMAP_THRESHOLD: i32 = -3;
        // SAFETY: called before there are other threads, with parameters glibc has.
        unsafe {
            mallopt(M_TOP_PAD, 64 << 20);
            mallopt(M_TRIM_THRESHOLD, 1 << 30);
            mallopt(M_MMAP_THRESHOLD, 32 << 20);
        }
    }
}

/// Gives what's been freed back to the system.
fn give_memory_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        // SAFETY: it can be called at any time.
        unsafe { malloc_trim(0) };
    }
}

/// `args` includes the program name.
pub fn main(args: impl IntoIterator<Item = String>) -> ExitCode {
    take_memory_in_big_steps();
    // Before anything can take long enough for the executable to be rebuilt underneath it.
    som_driver::this_build();
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(e.exit_code() as u8);
        }
    };

    match cli.command {
        Command::Run { path, build, .. } | Command::Test { path, build, .. } if build.trust.plan => {
            show_plan(&[path], &build.check, &targets(&build.check))
        }
        Command::Run { path, mut build, hot, args } => {
            build.check.hot = hot;
            run(&path, &build, &args, false)
        }
        Command::Test { path, build, filter, exact } => {
            // SAFETY: nothing else runs yet; the program started reads them from its environment.
            unsafe {
                if let Some(filter) = filter {
                    std::env::set_var(som_driver::TEST_FILTER_VAR, filter);
                }
                if exact {
                    std::env::set_var(som_driver::TEST_EXACT_VAR, "1");
                }
            }
            run(&path, &build, &[], true)
        }
        Command::Build {
            path,
            output,
            watch,
            build,
        } => {
            let targets = targets(&build.check);
            if !emits_apart(&build.check, &targets) {
                return ExitCode::FAILURE;
            }
            if output.is_some() && targets.len() > 1 {
                ui::error(msg![
                    message::command("-o"),
                    " names one file, but each target needs its own; without it, each goes in ",
                    message::path(format!("{}/<TRIPLE>/", toolchain::BUILD_DIR)),
                ]);
                return ExitCode::FAILURE;
            }
            if !path.exists() {
                ui::diagnostic(&missing_program(&path));
                return ExitCode::FAILURE;
            }
            let found = buildable(&path);
            if found.is_empty() {
                ui::error(msg![
                    "there's no package to build in ",
                    message::path(path.display()),
                    ": no ",
                    message::path(".som"),
                    " files",
                ]);
                return ExitCode::FAILURE;
            }
            if output.is_some() && found.len() > 1 {
                ui::error(msg![
                    message::command("-o"),
                    " names one file, but ",
                    message::path(path.display()),
                    format!(" has {} packages to build", found.len()),
                ]);
                return ExitCode::FAILURE;
            }
            if build.trust.plan {
                return show_plan(&found, &build.check, &targets);
            }
            if watch {
                return match (&found[..], &targets[..]) {
                    ([path], [target]) => watch::run(path, output.as_deref(), &build, target),
                    _ => {
                        ui::error(msg![message::command("--watch"), " builds one program for one target"]);
                        ExitCode::FAILURE
                    }
                };
            }
            let mut ok = true;
            for target in &targets {
                for path in &found {
                    ok &= build_one(path, output.as_deref(), &build, target);
                }
            }
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Command::Format { paths, check } => format::run(&paths, check),
        Command::Lsp { .. } => {
            som_lsp::serve();
            ExitCode::SUCCESS
        }
        Command::Api {
            path,
            args,
            command,
        } => match (command, path) {
            (Some(ApiCommand::Save { api }), _) => api_save(&api),
            (Some(ApiCommand::Check { api, base }), _) => api_check(&api, base.base.as_deref()),
            (None, path) => api_print(&path.unwrap_or_else(|| PathBuf::from(".")), &args),
        },
        Command::Package { path, args, command } => match command {
            Some(PackageCommand::Update { names, path, args }) => package_update(&path, &names, &args),
            Some(PackageCommand::System { path, args }) => package_system(&path, &args),
            None => package_print(&path.unwrap_or_else(|| PathBuf::from(".")), &args),
        },
        Command::Release { command } => match command {
            ReleaseCommand::Version { api, base } => release_version(&api, base.base.as_deref()),
            ReleaseCommand::Bump {
                api,
                base,
                at,
                from,
                prerelease,
                dry,
                build,
            } => release_bump(
                &api,
                base.base.as_deref(),
                at.as_deref(),
                from.as_deref(),
                prerelease.as_deref(),
                dry,
                build.as_deref(),
            ),
            ReleaseCommand::Changelog { api, base } => {
                release_changelog(&api, base.base.as_deref())
            }
        },
        #[cfg(debug_assertions)]
        Command::GenerateLibc { cc } => generate_libc(cc),
        Command::Check { path, fix, trust, check } => {
            let targets = targets(&check);
            if trust.plan {
                return show_plan(&[path], &check, &targets);
            }
            if !emits_apart(&check, &targets) {
                return ExitCode::FAILURE;
            }
            let mut ok = true;
            for target in &targets {
                let output = default_output(&path, target);
                progress::start(format!("checking {}", program_name(&output)), &output);
                // Its functions are checked against the C libraries made of it.
                if !build_extern(&path, &check, &trust, target, "som check") {
                    progress::finish(false);
                    ok = false;
                    continue;
                }
                let (checked, said) = match fix {
                    true => ui::kept(|| compile(&path, &check, target, &output, false)),
                    false => (compile(&path, &check, target, &output, false), Vec::new()),
                };
                let took = progress::finish(checked.is_some());
                if fix {
                    fix::apply(said, &path);
                }
                match checked {
                    Some(checked) => {
                        let took = took.map(|took| shown(&took)).unwrap_or_default();
                        let left = left_unproven(checked.unproven);
                        ui::success("checked", msg![program_for(&path, target), took, ui::tally(), left]);
                    }
                    None => ok = false,
                }
            }
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
    }
}

/// Where what `path` lets others use is kept: `api.txt` in a directory, `lib.api.txt` beside
/// `lib.som`.
fn api_file(path: &Path) -> PathBuf {
    match path.is_dir() {
        true => path.join("api.txt"),
        false => path.with_extension("api.txt"),
    }
}

/// What `path` lets others use, as `som api` writes it. `None` if it doesn't compile.
fn api_now(path: &Path, args: &CheckArgs) -> Option<Now> {
    let target = Target::host();
    let output = default_output(path, &target);
    let checked = compile(path, args, &target, &output, false)?;
    Some(Now {
        dump: som_driver::api(&checked.ast, &checked.names, &checked.typed, path),
        sources: som_driver::sources(&checked.ast, path),
    })
}

/// What a program is now: what it lets others use, and its files, each with a fingerprint
/// of its code.
struct Now {
    dump: String,
    sources: Vec<(String, String)>,
}

impl Now {
    /// As it's saved: under the `version`, the files, then what it lets others use.
    fn saved_as(&self, version: &str) -> String {
        format!(
            "version {version}\n{}{}",
            som_driver::sources_lines(&self.sources),
            self.dump
        )
    }
}

fn bad_version(version: &str) -> ExitCode {
    ui::error(msg![
        version.to_string(),
        " isn't a version: major.minor.patch"
    ]);
    ExitCode::FAILURE
}

/// `som package update`: each repository whose commit changed, from what to what.
fn package_update(path: &Path, names: &[String], args: &CheckArgs) -> ExitCode {
    let options = options(args, &Target::host(), false);
    let updated = match som_driver::update(path, &options.toolchain, names) {
        Ok(updated) => updated,
        Err(errors) => {
            report(
                path,
                som_driver::Failed {
                    errors,
                    warnings: Vec::new(),
                },
            );
            return ExitCode::FAILURE;
        }
    };
    for u in &updated {
        let change = match (&u.from, &u.to) {
            (Some(from), Some(to)) => format!("{from} -> {to}"),
            (None, Some(to)) => format!("at {to}"),
            (Some(_), None) => "no longer used".to_string(),
            (None, None) => continue,
        };
        println!("{}: {change}", u.what);
    }
    match updated.is_empty() {
        true => ui::success("up to date", message::path(path.display())),
        false => ui::success("updated", message::path(som_lang::LOCK_FILE)),
    }
    ExitCode::SUCCESS
}

/// `som package system`: the C libraries to install, a line each and nothing else, for a script.
fn package_system(path: &Path, args: &CheckArgs) -> ExitCode {
    match som_driver::system_libraries(path, &options(args, &Target::host(), false).toolchain) {
        Ok(names) => {
            names.iter().for_each(|name| println!("{name}"));
            ExitCode::SUCCESS
        }
        Err(errors) => {
            let warnings = Vec::new();
            report(path, som_driver::Failed { errors, warnings });
            ExitCode::FAILURE
        }
    }
}

/// `som package`: what the folder's `@package.som` says, a line for each part.
fn package_print(folder: &Path, args: &CheckArgs) -> ExitCode {
    let Some(file) = som_driver::package_file(folder) else {
        ui::error(msg![
            "no ",
            message::code(som_lang::PACKAGE_FILE),
            " in ",
            message::path(folder.display())
        ]);
        return ExitCode::FAILURE;
    };
    let package = match som_driver::package(&file, &options(args, &Target::host(), false)) {
        Ok(package) => package,
        Err(failed) => {
            report(&file, failed);
            return ExitCode::FAILURE;
        }
    };
    println!("name {}", package.name);
    if !package.about.is_empty() {
        println!("about {}", package.about);
    }
    if !package.license.is_empty() {
        println!("license {}", package.license);
    }
    for used in &package.uses {
        match used {
            som_driver::Dependency::Local(path) => println!("uses {}", path.display()),
            som_driver::Dependency::Git { url, at } => {
                match (som_driver::linked(url, folder), som_driver::pinned(url, at, folder)) {
                    (Some(Ok(place)), _) => {
                        println!("uses {url} from {} ({})", place.display(), som_lang::LOCAL_FILE)
                    }
                    (Some(Err(message)), _) => println!("uses {url} at {at} ({message})"),
                    (None, Some((commit, fetched))) => println!(
                        "uses {url} at {at} ({}{})",
                        &commit[..commit.len().min(10)],
                        if fetched { "" } else { ", not fetched yet" }
                    ),
                    (None, None) => println!("uses {url} at {at} (not locked yet)"),
                }
            }
            som_driver::Dependency::Registry { name, version } => {
                match som_driver::version_of(name, folder) {
                    Some((has, fetched)) => println!(
                        "uses {name} {version} ({has}{})",
                        if fetched { "" } else { ", not fetched yet" }
                    ),
                    None => println!("uses {name} {version} (not locked yet)"),
                }
            }
            som_driver::Dependency::System(library) => println!("uses system library {}", library.name),
            som_driver::Dependency::Extern(code) => match som_driver::pinned(&code.url, &code.at, folder) {
                Some((commit, fetched)) => println!(
                    "uses extern code {} at {} as {} ({}{})",
                    code.url,
                    code.at,
                    code.name,
                    &commit[..commit.len().min(10)],
                    if fetched { "" } else { ", not fetched yet" }
                ),
                None => println!("uses extern code {} at {} as {} (not locked yet)", code.url, code.at, code.name),
            },
        }
    }
    for step in &package.build {
        println!("builds {} {}", step.program, step.args.join(" "));
    }
    ExitCode::SUCCESS
}

/// `som api PATH`: prints what `path` lets others use.
fn api_print(path: &Path, args: &CheckArgs) -> ExitCode {
    match api_now(path, args) {
        Some(now) => {
            print!("{}", now.dump);
            ExitCode::SUCCESS
        }
        None => ExitCode::FAILURE,
    }
}

/// Writes `now` as what's saved for `api`, under `version`.
fn write_saved(api: &ApiArgs, now: &Now, version: &str) -> ExitCode {
    let saved = api.saved();
    match std::fs::write(&saved, now.saved_as(version)) {
        Ok(()) => {
            ui::success("saved", message::path(saved.display()));
            ExitCode::SUCCESS
        }
        Err(e) => {
            ui::error(msg![
                "can't write ",
                message::path(saved.display()),
                ": ",
                e.to_string()
            ]);
            ExitCode::FAILURE
        }
    }
}

/// `som api save`: saves it, under the version it said before, or the first if it said none.
fn api_save(api: &ApiArgs) -> ExitCode {
    let Some(now) = api_now(&api.path, &api.args) else {
        return ExitCode::FAILURE;
    };
    // A baseline saved without a version is the one that stands for none.
    let kept = (std::fs::read_to_string(api.saved()).ok()).map(|text| {
        som_driver::dump_version(&text).unwrap_or_else(|| som_driver::DEFAULT_VERSION.to_string())
    });
    let version = kept.unwrap_or_else(|| som_driver::INITIAL_VERSION.to_string());
    write_saved(api, &now, &version)
}

/// `som release bump`: the version after what changed, or `at`, printed, and saved unless
/// `dry`, or `base` says what to compare with, which leaves nothing to save over.
fn release_bump(
    api: &ApiArgs,
    base: Option<&str>,
    at: Option<&str>,
    from: Option<&str>,
    prerelease: Option<&str>,
    dry: bool,
    build: Option<&str>,
) -> ExitCode {
    for (what, text) in [
        ("a prerelease label", prerelease),
        ("build metadata", build),
    ] {
        if let Some(text) = text
            && !som_driver::is_label(text)
        {
            return bad_label(what, text);
        }
    }
    let (next, now) = match at {
        Some(at) => {
            // What it says of which release it is: build metadata isn't part of that.
            let Some(version) = som_driver::release(at) else {
                return bad_version(at);
            };
            let Some(now) = api_now(&api.path, &api.args) else {
                return ExitCode::FAILURE;
            };
            (version, now)
        }
        None => {
            let Some(since) = api_since(api, base) else {
                return ExitCode::FAILURE;
            };
            match upcoming(&since, &api.dir(), from, prerelease) {
                Ok(next) => (next, since.now),
                Err(version) => return bad_version(&version),
            }
        }
    };
    if dry || base.is_some() {
        match build.and_then(|build| som_driver::with_build(&next, build)) {
            Some(with_build) => println!("{with_build}"),
            None => println!("{next}"),
        }
        return ExitCode::SUCCESS;
    }
    let saved = write_saved(api, &now, &next);
    if saved == ExitCode::SUCCESS {
        println!("{next}");
    }
    saved
}

/// The saved API, and what changed since.
struct Since {
    file: PathBuf,
    /// The version it says, or the one that stands for none.
    version: String,
    changes: Vec<som_driver::Change>,
    /// The files whose code changed, if what was saved says what the code of each was.
    files: Option<Vec<String>>,
    now: Now,
    /// Nothing was saved yet, so this would be the first release.
    first: bool,
}

/// The version after `since`, from `from` or the one it says, as a prerelease of
/// `prerelease` if given: the next one by what changed, a patch for code that did and the
/// API didn't, and the same when neither did. With nothing saved, it's the first release. A
/// new prerelease is numbered after those already tagged in the git repository at `dir`,
/// as `v<version>-<label>.<n>`. `Err` has the version that isn't one.
fn upcoming(
    since: &Since,
    dir: &Path,
    from: Option<&str>,
    prerelease: Option<&str>,
) -> Result<String, String> {
    let next = if since.first && from.is_none() {
        let first = som_driver::INITIAL_VERSION;
        Ok(match prerelease {
            None => first.to_string(),
            Some(label) => format!("{first}-{label}.1"),
        })
    } else {
        let version = from.unwrap_or(&since.version);
        let next = match som_driver::nothing_to_release(&since.changes, since.files.as_deref()) {
            true => som_driver::release(version),
            false => match prerelease {
                None => som_driver::next_version(version, &since.changes),
                Some(label) => som_driver::next_prerelease(version, &since.changes, label),
            },
        };
        next.ok_or_else(|| version.to_string())
    }?;
    // The first of a series is `.1` until the tags say some are used.
    match prerelease.and_then(|label| {
        next.strip_suffix(&format!("-{label}.1"))
            .map(|c| (c, label))
    }) {
        Some((core, label)) => Ok(format!("{core}-{label}.{}", next_tagged(dir, core, label))),
        None => Ok(next),
    }
}

/// The number after the highest of `v<core>-<label>.<n>` tagged in the git repository at `dir`:
/// 1 if there are none, or no repository.
fn next_tagged(dir: &Path, core: &str, label: &str) -> u64 {
    let prefix = format!("v{core}-{label}.");
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["tag", "--list", &format!("{prefix}*")])
        .output();
    let Ok(output) = output else {
        return 1;
    };
    let tags = String::from_utf8_lossy(&output.stdout);
    let highest = (tags.lines())
        .filter_map(|tag| tag.strip_prefix(&prefix)?.parse::<u64>().ok())
        .max();
    highest.map_or(1, |n| n + 1)
}

/// What `api` saved, as the text of the file, and where it was found: `None` for the text if
/// nothing was saved there. With `base`, as of that git ref. `Err` if it can't be had, which
/// has been said.
fn read_saved(api: &ApiArgs, base: Option<&str>) -> Result<(PathBuf, Option<String>), ()> {
    let file = api.saved();
    let Some(rev) = base else {
        return match std::fs::read_to_string(&file) {
            Ok(text) => Ok((file, Some(text))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((file, None)),
            Err(e) => {
                ui::error(msg![
                    "can't read ",
                    message::path(file.display()),
                    ": ",
                    e.to_string()
                ]);
                Err(())
            }
        };
    };
    // Asked from where the file is, so the path is its name there.
    let dir = match file.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned());
    let shown = PathBuf::from(format!("{rev}:{}", file.display()));
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(&dir)
        .arg("show")
        .arg(format!("{rev}:./{}", name.unwrap_or_default()))
        .output();
    match output {
        Ok(out) if out.status.success() => Ok((
            shown,
            Some(String::from_utf8_lossy(&out.stdout).into_owned()),
        )),
        Ok(out) => {
            let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
            // Nothing saved at that ref yet is a first release, as nothing saved is.
            if said.contains("does not exist in") || said.contains("exists on disk, but not in") {
                return Ok((shown, None));
            }
            ui::error(msg![
                "can't read ",
                message::path(shown.display()),
                " from git: ",
                said
            ]);
            Err(())
        }
        Err(e) => {
            ui::error(msg!["can't run git: ", e.to_string()]);
            Err(())
        }
    }
}

/// What changed in `api` since it was saved, or since it was at `base`. With nothing saved,
/// none of it is known, and it's the first release. `None` if it doesn't compile or what was
/// saved can't be read.
fn api_since(api: &ApiArgs, base: Option<&str>) -> Option<Since> {
    let now = api_now(&api.path, &api.args)?;
    let (file, before) = read_saved(api, base).ok()?;
    let Some(before) = before else {
        return Some(Since {
            file,
            version: som_driver::INITIAL_VERSION.to_string(),
            changes: Vec::new(),
            files: None,
            now,
            first: true,
        });
    };
    let version = som_driver::dump_version(&before)
        .unwrap_or_else(|| som_driver::DEFAULT_VERSION.to_string());
    let changes = som_driver::api_changes(&before, &now.dump);
    let files = som_driver::dump_sources(&before)
        .map(|saved| som_driver::file_changes(&saved, &now.sources));
    Some(Since {
        file,
        version,
        changes,
        files,
        now,
        first: false,
    })
}

/// `som api check`: succeeds if nothing changed, and says what did if something has.
fn api_check(api: &ApiArgs, base: Option<&str>) -> ExitCode {
    let Some(since) = api_since(api, base) else {
        return ExitCode::FAILURE;
    };
    if since.first {
        ui::error(msg![
            "nothing is saved at ",
            message::path(since.file.display()),
            " yet: `som api save ",
            api.path.display().to_string(),
            "` saves it"
        ]);
        return ExitCode::FAILURE;
    }
    if since.changes.is_empty() {
        ui::success("unchanged", message::path(since.file.display()));
        return ExitCode::SUCCESS;
    }
    ui::error(msg![
        "what ",
        message::path(api.path.display()),
        " lets others use isn't what ",
        message::path(since.file.display()),
        " says"
    ]);
    print!("{}", som_driver::plain_diff(&since.changes));
    println!(
        "to keep it, save it again: som api save {}",
        api.path.display()
    );
    ExitCode::FAILURE
}

/// What a prerelease's label or a build's metadata is made of, for saying what's wrong.
fn bad_label(what: &str, text: &str) -> ExitCode {
    ui::error(msg![
        text.to_string(),
        format!(" isn't {what}: letters, digits, - and ., none empty")
    ]);
    ExitCode::FAILURE
}

/// `som release version`: the version that was saved, and nothing else. Nothing saved, or
/// saved without a version, is the one that stands for none: `0.0.0`.
fn release_version(api: &ApiArgs, base: Option<&str>) -> ExitCode {
    let Ok((_, text)) = read_saved(api, base) else {
        return ExitCode::FAILURE;
    };
    let version = text.and_then(|text| som_driver::dump_version(&text));
    println!(
        "{}",
        version.unwrap_or_else(|| som_driver::DEFAULT_VERSION.to_string())
    );
    ExitCode::SUCCESS
}

/// `som release changelog`: what changed, as markdown.
fn release_changelog(api: &ApiArgs, base: Option<&str>) -> ExitCode {
    let Some(since) = api_since(api, base) else {
        return ExitCode::FAILURE;
    };
    // With nothing saved, all of it is new.
    if since.first {
        let all = som_driver::api_changes("", &since.now.dump);
        print!("{}", som_driver::changelog(&all, &[]));
        return ExitCode::SUCCESS;
    }
    let files = since.files.as_deref().unwrap_or_default();
    print!("{}", som_driver::changelog(&since.changes, files));
    ExitCode::SUCCESS
}

/// `, 3 checks left to run time in 2 @draft functions`, or nothing where all is proven.
fn left_unproven(left: som_driver::LeftUnproven) -> Message {
    if left.checks == 0 {
        return Message::default();
    }
    let s = |n: usize| if n == 1 { "" } else { "s" };
    msg![
        format!(", {} check{} left to run time in {} ", left.checks, s(left.checks), left.functions),
        message::code("@draft"),
        format!(" function{}", s(left.functions))
    ]
}

/// What `args` say to check for `target` with: its tests, with `test`.
fn options(args: &CheckArgs, target: &Target, test: bool) -> Options {
    ui::show_hints(args.hints);
    let toolchain = Toolchain {
        cc: args.cc.clone().unwrap_or_else(toolchain::c_compiler),
        target: target.clone(),
        library_dirs: args.library_dirs.clone(),
        profiling: args.profile.is_some(),
        profile_only: args.profile.clone().filter(|p| !p.is_empty()),
        stack: args.stack,
        check_proofs: args.check_proofs,
        every_module: test,
    };
    Options {
        toolchain,
        test,
        no_cache: args.no_cache,
        strict: args.strict,
        hot: args.hot,
        no_optimize: args.no_optimize,
        ..Options::default()
    }
}

/// Loads and checks a program, writing whichever requested stages it gets to and
/// printing its errors. `None` if there were any. Tokens and the AST are written even
/// when later checks fail, which is when they're most useful. With `test`, the program is
/// its `@test`s instead of `main`.
fn compile(
    path: &Path,
    args: &CheckArgs,
    target: &Target,
    output: &Path,
    test: bool,
) -> Option<Checked> {
    let emits = &args.emit;
    if !path.exists() {
        ui::diagnostic(&missing_program(path));
        return None;
    }

    let options = options(args, target, test);
    // The standard library and the program's libraries as saved, unless it's the program, or
    // has errors of its own: then it's checked with the program, which says what they are
    // where they are.
    let library = (!som_driver::stdlib::contains(path))
        .then(|| som_driver::Session::saved_or_check(path, &options))
        .flatten();
    let (ast, errors) = match &library {
        Some(library) => som_driver::load_on_session(library, path, &options.toolchain),
        None => som_driver::load(path, &options.toolchain),
    };
    let mut ok = true;
    for e in emits {
        ok &= match e.stage {
            Stage::Tokens => write(e, output, &som_driver::dump_tokens(&ast)),
            Stage::Ast => write(e, output, &ast.dump()),
            Stage::Mir | Stage::C | Stage::Wgsl => true,
        };
    }
    if !errors.is_empty() {
        report(
            path,
            Failed {
                errors: errors.into_iter().map(Error::Load).collect(),
                warnings: Vec::new(),
            },
        );
        return None;
    }

    let checked = match &library {
        Some(library) => som_driver::check_loaded_on(ast, &options, library),
        None => som_driver::check_loaded(ast, &options),
    };
    let checked = match checked {
        Ok(checked) => checked,
        Err(failed) => {
            report(path, failed);
            return None;
        }
    };
    for warning in &checked.warnings {
        ui::warning(warning);
    }
    for e in emits {
        ok &= match e.stage {
            Stage::Mir => write(e, output, &checked.mir.to_string()),
            Stage::C => match som_driver::emit_c(&checked) {
                Ok(c) => write(e, output, &c),
                Err(error) => {
                    ui::diagnostic(&error.to_diagnostic());
                    false
                }
            },
            Stage::Wgsl => write_shaders(e, output, &checked.shaders),
            Stage::Tokens | Stage::Ast => true,
        };
    }
    ok.then_some(checked)
}

fn missing_program(path: &Path) -> Diagnostic {
    let error = Diagnostic::error(msg![message::path(path.display()), " does not exist"]);
    let with_extension = path.with_extension(toolchain::SOURCE_EXTENSION);
    if path.extension().is_none() && with_extension.is_file() {
        return error.with_hint(msg![
            "did you mean ",
            message::path(with_extension.display()),
            "?"
        ]);
    }
    let name = path
        .file_stem()
        .map_or(som_lang::ENTRY_POINT.into(), |s| s.to_string_lossy());
    let dir = path.with_extension("");
    let file = format!("{name}.{}", toolchain::SOURCE_EXTENSION);
    error.with_hint(msg![
        "create ",
        message::path(dir.with_file_name(file).display()),
        ", or a directory ",
        message::path(format!("{}/", dir.display())),
        " with a ",
        message::path(toolchain::MAIN_FILE),
        " in it",
    ])
}

/// Each shader in a file of its own, `main.stripes.wgsl`, or with `wgsl=-` all of them on
/// standard output, each after a line naming it.
fn write_shaders(emit: &Emit, output: &Path, shaders: &[som_driver::Shader]) -> bool {
    let source = |shader: &som_driver::Shader| shader.wgsl.clone();
    if emit.to.as_deref() == Some(Path::new(STDOUT)) {
        for shader in shaders {
            print!("// shader: {}\n{}\n", shader.name, source(shader));
        }
        return true;
    }
    let stem = output
        .file_stem()
        .map_or("main".into(), |s| s.to_string_lossy());
    let mut ok = true;
    for shader in shaders {
        let file = format!("{stem}.{}.wgsl", shader.name);
        let path = match &emit.to {
            Some(dir) => dir.join(&file),
            None => output.with_file_name(&file),
        };
        let one = Emit {
            stage: emit.stage,
            to: Some(path),
        };
        ok &= write(&one, output, &source(shader));
    }
    ok
}

fn write(emit: &Emit, output: &Path, contents: &str) -> bool {
    let path = emit
        .to
        .clone()
        .unwrap_or_else(|| output.with_extension(emit.stage.extension()));
    if path.as_os_str() == STDOUT {
        print!("{contents}");
        return true;
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        let _ = std::fs::create_dir_all(dir);
    }
    match std::fs::write(&path, contents) {
        Ok(()) => {
            ui::success("wrote", message::path(path.display()));
            true
        }
        Err(e) => {
            ui::error(msg![
                "could not write ",
                message::path(path.display()),
                format!(": {e}")
            ]);
            false
        }
    }
}

/// A program's errors, then a summary like rustc's.
fn report(path: &Path, failed: Failed) {
    let Failed { errors, warnings } = failed;
    for warning in &warnings {
        ui::warning(warning);
    }
    for error in &errors {
        ui::diagnostic(&error.to_diagnostic());
    }
    let tally = ui::tally();
    ui::error(msg![
        "could not compile ",
        message::path(path.display()),
        " due to ",
        message::tally(message::Tally::Errors, errors.len()),
        tally,
    ]);
    ui::tally();
}

/// Compiles the C code of the package at `path` and the packages it uses, and runs their `build`s, once that's
/// trusted: whether it could. `command` is what was typed.
fn build_extern(path: &Path, check: &CheckArgs, trust: &TrustArgs, target: &Target, command: &str) -> bool {
    let planned = match som_driver::Plan::of(path, &options(check, target, false)) {
        Ok(plan) if !plan::trusted(&plan, trust.trust, command, path) => return false,
        Ok(plan) => plan.run(),
        Err(errors) => Err(errors),
    };
    planned.map_err(|errors| report_errors(path, errors)).is_ok()
}

/// `--plan`: shows what building each of `paths` for each of `targets` runs.
fn show_plan(paths: &[PathBuf], check: &CheckArgs, targets: &[Target]) -> ExitCode {
    let mut code = ExitCode::SUCCESS;
    for target in targets {
        for path in paths {
            if paths.len() * targets.len() > 1 {
                println!("== {} {}", path.display(), target.triple().map_or("", |t| t.name()));
            }
            match som_driver::Plan::of(path, &options(check, target, false)) {
                Ok(plan) => plan::show(&plan),
                Err(errors) => {
                    report_errors(path, errors);
                    code = ExitCode::FAILURE;
                }
            }
        }
    }
    code
}

fn report_errors(path: &Path, errors: Vec<som_driver::Error>) {
    report(
        path,
        Failed {
            errors,
            warnings: Vec::new(),
        },
    );
}

/// Where a program's executable goes by default: in the build folder next to its
/// `main.som`, named after it: `example/build/example` for the directory `example`,
/// `.build/hello` for `hello.som`. Another system's go in `.build/<triple>/`.
/// Builds the package at `path` for `target`, the program to `output` if it's
/// given: whether it could.
fn build_one(path: &Path, output: Option<&Path>, build: &BuildArgs, target: &Target) -> bool {
    if som_driver::stdlib::root().is_some_and(|root| path.canonicalize().is_ok_and(|p| p == root)) {
        return build_std(path, &build.check, target);
    }
    if is_library(path) {
        return build_library(path, build, target);
    }
    let output = output.map_or_else(|| default_output(path, target), Path::to_path_buf);
    progress::start(format!("building {}", program_name(&output)), &output);
    let started = std::time::SystemTime::now();
    let key = fresh_key(path, build, target);
    let exe = target.executable(&output);
    let up_to_date = || (key.as_ref()).is_some_and(|key| som_driver::fresh::up_to_date(&output, &exe, key));
    let was = up_to_date();
    let mut kept = incremental(path, build, target);
    if let Some(program) = &mut kept && !was {
        program.start(&output, &build_options(build));
    }
    let extern_built = build_extern(path, &build.check, &build.trust, target, "som build");
    // Nothing's changed since it was built: building it again would make the same.
    if extern_built && was && up_to_date() {
        progress::finish(true);
        ui::success("built", msg![message::path(exe.display()), " (up to date)"]);
        return target.os() != toolchain::Os::Web || page(&exe).is_some();
    }
    let built = extern_built
        .then(|| build_program(path, build, target, &output, kept))
        .flatten()
        .and_then(|(checked, exe)| {
            // Not if it said anything, which building it again says again.
            if let Some(key) = &key
                && !checked.warnings.iter().any(ui::shown)
            {
                som_driver::fresh::record(&checked, &output, &exe, key, started);
            }
            let unproven = checked.unproven;
            std::mem::forget(checked);
            Some((exe, unproven))
        });
    let took = progress::finish(built.is_some());
    let Some((exe, unproven)) = built else {
        return false;
    };
    let took = took.map(|took| shown(&took)).unwrap_or_default();
    ui::success("built", msg![message::path(exe.display()), took, left_unproven(unproven)]);
    target.os() != toolchain::Os::Web || page(&exe).is_some()
}

/// How the program at `path` is built for `target` with `build`, for whether it's up to date
/// ([`som_driver::fresh`]): `None` if it's to be built again whatever, as with `--no-cache`,
/// or `--emit`, which writes what only building it again gives.
fn fresh_key(path: &Path, build: &BuildArgs, target: &Target) -> Option<String> {
    if build.check.no_cache || !build.check.emit.is_empty() {
        return None;
    }
    let options = options(&build.check, target, false);
    let hints = if build.check.hints { "hints" } else { "" };
    // Which program: another may have been built to the same `-o`.
    let program = path.canonicalize().ok()?;
    let program = program.to_string_lossy();
    Some(som_driver::fresh::key(
        &options,
        &[&program, &build.optimization.0.flag(), hints],
    ))
}

/// What there is to build at `path`: the package it is, or else those in the
/// folders in it, the libraries first, as programs may use them. Not in a `.build`, or a
/// folder hidden with a `.`; and not in a package, whose folders are its own.
fn buildable(path: &Path) -> Vec<PathBuf> {
    if !path.is_dir() || path.join(toolchain::MAIN_FILE).exists() || is_library(path) {
        return match path.exists() {
            true => vec![path.to_path_buf()],
            false => Vec::new(),
        };
    }
    let mut folders: Vec<PathBuf> = (std::fs::read_dir(path).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(|p| {
            p.is_dir()
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    folders.sort();
    let (libraries, programs): (Vec<PathBuf>, Vec<PathBuf>) = folders
        .iter()
        .flat_map(|folder| buildable(folder))
        .partition(|p| is_library(p));
    libraries.into_iter().chain(programs).collect()
}

/// Whether `path` is a library, rather than a program: a folder of `.som` files with no
/// `main.som` to start at.
fn is_library(path: &Path) -> bool {
    let som = |entry: std::fs::DirEntry| entry.path().extension().is_some_and(|e| e == "som");
    path.is_dir()
        && !path.join(toolchain::MAIN_FILE).exists()
        && std::fs::read_dir(path).is_ok_and(|mut entries| entries.any(|e| e.is_ok_and(som)))
}

/// Checks the standard library on its own, as it's the program and not a library after
/// itself, and saves it in its `.build` as `std.sompkg`: whether it could. Where it has
/// errors, it's checked as a program is, which says what they are.
fn build_std(folder: &Path, args: &CheckArgs, target: &Target) -> bool {
    let options = options(args, target, false);
    let output = toolchain::build_dir(folder, target).join("std");
    progress::start("building std".to_string(), &output);
    let built = som_driver::Session::saved_or_check(folder, &options);
    let took = progress::finish(built.is_some());
    if built.is_none() {
        compile(folder, args, target, &output, false);
        return false;
    }
    let saved = toolchain::build_dir(folder, target).join("std.sompkg");
    let took = took.map(|took| shown(&took)).unwrap_or_default();
    ui::success("built", msg![message::path(saved.display()), took]);
    true
}

/// Checks the library in `folder` after what it uses, and saves it in its own `.build`, for
/// `target`: whether it could. Where there's nothing to check it after, it's checked as a
/// program is, which says why.
fn build_library(folder: &Path, build: &BuildArgs, target: &Target) -> bool {
    let args = &build.check;
    let options = options(args, target, false);
    let name = som_driver::package_name(folder, &options);
    let output = toolchain::build_dir(folder, target).join(&name);
    progress::start(format!("building {name}"), &output);
    if !build_extern(folder, &build.check, &build.trust, target, "som build") {
        progress::finish(false);
        return false;
    }
    let built = som_driver::Session::build(folder, &options);
    let took = progress::finish(matches!(built, Some(som_driver::Built::Saved(_))));
    match built {
        Some(som_driver::Built::Saved(saved)) => {
            let took = took.map(|took| shown(&took)).unwrap_or_default();
            ui::success("built", msg![message::path(saved.display()), took]);
            true
        }
        Some(som_driver::Built::Failed(failed)) => {
            report(folder, failed);
            false
        }
        Some(som_driver::Built::Unwritten(path, e)) => {
            ui::error(msg![
                "could not write ",
                message::path(path.display()),
                format!(": {e}")
            ]);
            false
        }
        None => {
            compile(folder, args, target, &output, false);
            false
        }
    }
}

/// What a program built to `output` is called: `chip8`.
fn program_name(output: &Path) -> String {
    output
        .file_name()
        .map_or("program".into(), |name| name.to_string_lossy().into_owned())
}

/// How long building took, to say after what it built: ` in 3.8 s (usually 3.6 s)`. How long each
/// pass took is shown first, if it took much longer than usual.
fn shown(took: &progress::Took) -> String {
    if let Some(passes) = &took.passes {
        eprint!("{passes}");
    }
    took.said()
}

fn default_output(path: &Path, target: &Target) -> PathBuf {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let (root, name) = if canonical.is_dir() {
        (path.to_path_buf(), canonical.file_name())
    } else {
        (som_driver::program_root(path), canonical.file_stem())
    };
    toolchain::build_dir(&root, target).join(name.unwrap_or("program".as_ref()))
}

/// Checks the program at `path` and builds it to `output`: from what an earlier build kept of its
/// packages, if it has any.
fn build_program(
    path: &Path,
    build: &BuildArgs,
    target: &Target,
    output: &Path,
    kept: Option<Incremental>,
) -> Option<(Checked, PathBuf)> {
    let Some(mut program) = kept else {
        let checked = compile(path, &build.check, target, output, false)?;
        let exe = build_to(&checked, output, build)?;
        return Some((checked, exe));
    };
    if !can_write(output, &options(&build.check, target, false).toolchain) {
        return None;
    }
    let built = said(path, program.build(output, &build_options(build)));
    // The process ends soon, which is quicker than freeing all it has.
    std::mem::forget(program);
    built
}

/// The program at `path`, if it's one to build from what's kept of its packages.
fn incremental(path: &Path, build: &BuildArgs, target: &Target) -> Option<Incremental> {
    let options = options(&build.check, target, false);
    let suits = path.exists() && build.check.emit.is_empty() && Incremental::suits(path, &options, &build_options(build));
    suits.then(|| Incremental::new(path, options))
}

/// What was built of the program at `path`, its warnings shown, or why it wasn't.
fn said(path: &Path, built: Result<(Checked, PathBuf), NotBuilt>) -> Option<(Checked, PathBuf)> {
    match built {
        Ok((checked, exe)) => {
            for warning in &checked.warnings {
                ui::warning(warning);
            }
            return Some((checked, exe));
        }
        Err(NotBuilt::Failed(failed)) => report(path, failed),
        Err(NotBuilt::Build(e)) => ui::diagnostic(&e.to_diagnostic()),
    }
    None
}

fn build_to(checked: &Checked, output: &Path, args: &BuildArgs) -> Option<PathBuf> {
    if !can_write(output, &checked.toolchain) {
        return None;
    }
    som_driver::build(checked, output, &build_options(args))
        .map_err(|e| ui::diagnostic(&e.to_diagnostic()))
        .ok()
}

/// Whether a program can be built to `output` with `toolchain`, the folder it goes in made if
/// there's none; if not, it's said why.
fn can_write(output: &Path, toolchain: &toolchain::Toolchain) -> bool {
    if output.is_dir() {
        ui::diagnostic(
            &Diagnostic::error(msg![
                "cannot write the executable to ",
                message::path(output.display()),
                ": it is a directory",
            ])
            .with_hint(msg![
                "choose another name with ",
                message::command("-o <FILE>")
            ]),
        );
        return false;
    }
    if let Err(missing) = toolchain.check_target() {
        ui::diagnostic(&missing.to_diagnostic());
        return false;
    }
    if let Some(dir) = output.parent().filter(|d| !d.as_os_str().is_empty())
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        ui::error(msg![
            "could not create ",
            message::path(dir.display()),
            format!(": {e}")
        ]);
        return false;
    }
    true
}

fn build_options(args: &BuildArgs) -> BuildOptions {
    BuildOptions {
        on_command: args
            .verbose
            .then_some(|command: &str| ui::success("running", message::command(command))),
        opt_level: args.optimization.0,
    }
}

/// Writes the page that runs `wasm` in a browser beside it: its path.
fn page(wasm: &Path) -> Option<PathBuf> {
    match som_driver::web_page(wasm) {
        Ok(page) => {
            ui::success("page", message::path(page.display()));
            Some(page)
        }
        Err(e) => {
            ui::error(msg![
                "could not write the page for ",
                message::path(wasm.display()),
                format!(": {e}")
            ]);
            None
        }
    }
}

/// The first port a program for the web is served on, or the first free one after it.
const PORT: u16 = 8000;

/// Builds the program for the web, with its page, and serves them for a browser until
/// stopped, opening one. `args` go to the program through the page's address.
fn serve(checked: &Checked, output: &Path, build: &BuildArgs, args: &[String]) -> ExitCode {
    let Some(wasm) = build_to(checked, output, build) else {
        return ExitCode::FAILURE;
    };
    let Some(page) = page(&wasm) else {
        return ExitCode::FAILURE;
    };
    let dir = page.parent().unwrap_or(Path::new(".")).to_path_buf();
    let (listener, port) = match serve::listen(PORT) {
        Ok(found) => found,
        Err(e) => {
            ui::error(format!("could not listen for the browser: {e}"));
            return ExitCode::FAILURE;
        }
    };
    let query: Vec<String> = (args.iter())
        .map(|arg| format!("arg={}", serve::percent_encoded(arg)))
        .collect();
    let url = match query.is_empty() {
        true => format!("http://localhost:{port}/"),
        false => format!("http://localhost:{port}/?{}", query.join("&")),
    };
    ui::success("serving", msg![message::path(&url), " (Ctrl-C stops)"]);
    if !serve::open(&url) {
        ui::error(msg![
            "could not open a browser: open ",
            message::path(&url),
            " in one"
        ]);
    }
    serve::serve(listener, dir);
    ExitCode::SUCCESS
}

/// Builds and runs the program, or with `test`, its tests.
fn run(path: &Path, build: &BuildArgs, args: &[String], test: bool) -> ExitCode {
    let targets = targets(&build.check);
    let [target] = &targets[..] else {
        let command = if test { "som test" } else { "som run" };
        ui::error(msg![
            message::command(command),
            " runs one program: give it one ",
            message::command("--target"),
            " at most"
        ]);
        return ExitCode::FAILURE;
    };
    let output = default_output(path, target);
    progress::start(format!("building {}", program_name(&output)), &output);
    let command = if test { "som test" } else { "som run" };
    let kept = (!test).then(|| incremental(path, build, target)).flatten();
    if let Some(program) = kept {
        return run_kept(program, path, build, args, target, &output);
    }
    let checked = build_extern(path, &build.check, &build.trust, target, command)
        .then(|| compile(path, &build.check, target, &output, test))
        .flatten();
    let Some(checked) = checked else {
        progress::finish(false);
        return ExitCode::FAILURE;
    };
    // Its tests print their results here, run by node.
    if target.os() == toolchain::Os::Web && !test {
        progress::finish(true);
        return serve(&checked, &output, build, args);
    }
    let dir = std::env::temp_dir().join(format!("som-run-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        ui::error(msg![
            "could not create ",
            message::path(dir.display()),
            format!(": {e}")
        ]);
        return ExitCode::FAILURE;
    }
    let code = match build.check.hot {
        true => run_hot(checked, &dir, build, args, path, target, &output),
        false => run_in(&checked, &dir, build, args),
    };
    let _ = std::fs::remove_dir_all(&dir);
    code
}

/// [`run_in`], with its shaders swapped in as they're saved (`som run --hot`): the program at
/// `path` is checked again for `target` each time, as if built to `output`.
/// Runs `program`, the one at `path`, built from what's kept of its packages: beside `output`, from a
/// copy, so it can be built again while it runs.
fn run_kept(
    mut program: Incremental,
    path: &Path,
    build: &BuildArgs,
    args: &[String],
    target: &Target,
    output: &Path,
) -> ExitCode {
    // What's built to be swapped as it runs is another program than `som build`'s.
    let mut output = output.to_path_buf();
    if build.check.hot {
        output.as_mut_os_string().push("-hot");
    }
    program.start(&output, &build_options(build));
    let built = (build_extern(path, &build.check, &build.trust, target, "som run")
        && can_write(&output, &options(&build.check, target, false).toolchain))
    .then(|| said(path, program.build(&output, &build_options(build))))
    .flatten();
    let took = progress::finish(built.is_some());
    let Some((checked, exe)) = built else {
        return ExitCode::FAILURE;
    };
    if let Some(took) = took {
        shown(&took);
    }
    let copy = std::env::temp_dir().join(format!("som-run-{}", std::process::id()));
    let copied = std::fs::create_dir_all(&copy).and_then(|()| {
        let to = copy.join(exe.file_name().unwrap_or("program".as_ref()));
        std::fs::copy(&exe, &to).map(|_| to)
    });
    // A program that runs doesn't need its file on Linux: gone then, it isn't left when this is stopped.
    let started = || {
        if cfg!(target_os = "linux") {
            let _ = std::fs::remove_dir_all(&copy);
        }
    };
    let code = match copied {
        Ok(exe) => {
            let mut command = som_driver::command(&checked, &exe, args);
            give_memory_back();
            match build.check.hot {
                true => hot::run(checked, command, &output, started, || {
                    let (checked, mut said) = ui::kept(|| {
                        let ready = build_extern(path, &build.check, &build.trust, target, "som run");
                        ready.then(|| program.check())
                    });
                    match checked {
                        Some(Ok(checked)) => Ok(checked),
                        Some(Err(failed)) => Err(ui::kept(|| report(path, failed)).1),
                        None => Err(std::mem::take(&mut said)),
                    }
                }),
                false => {
                    let child = command.spawn();
                    started();
                    // It can run for long, and needs none of what it was made from.
                    drop((checked, program));
                    give_memory_back();
                    match child.and_then(|mut child| child.wait()) {
                        // Exit codes are a byte; a program killed by a signal has none.
                        Ok(status) => ExitCode::from(status.code().unwrap_or(1) as u8),
                        Err(e) => {
                            ui::error(format!("could not start the program: {e}"));
                            ExitCode::FAILURE
                        }
                    }
                }
            }
        }
        Err(e) => {
            ui::error(msg!["could not copy the program to ", message::path(copy.display()), format!(": {e}")]);
            ExitCode::FAILURE
        }
    };
    let _ = std::fs::remove_dir_all(&copy);
    code
}

fn run_hot(
    checked: Checked,
    dir: &Path,
    build: &BuildArgs,
    args: &[String],
    path: &Path,
    target: &Target,
    output: &Path,
) -> ExitCode {
    let Some(exe) = build_to(&checked, &dir.join("program"), build) else {
        progress::finish(false);
        return ExitCode::FAILURE;
    };
    if let Some(took) = progress::finish(true) {
        shown(&took);
    }
    let check = CheckArgs { emit: Vec::new(), no_optimize: true, ..build.check.clone() };
    let command = som_driver::command(&checked, &exe, args);
    let again = || {
        let (checked, said) = ui::kept(|| compile(path, &check, target, output, false));
        checked.ok_or(said)
    };
    hot::run(checked, command, output, || (), again)
}

fn run_in(checked: &Checked, dir: &Path, build: &BuildArgs, args: &[String]) -> ExitCode {
    let Some(exe) = build_to(checked, &dir.join("program"), build) else {
        progress::finish(false);
        return ExitCode::FAILURE;
    };
    // Gone before the program says anything; still there if it took much longer than usual.
    if let Some(took) = progress::finish(true) {
        shown(&took);
    }
    // Not last time's, if it ends before it writes this time's.
    let report = (checked.toolchain.profiling).then(|| som_driver::profile_report(checked, &exe));
    if let Some(report) = &report {
        let _ = std::fs::remove_file(report);
    }
    match som_driver::run(checked, &exe, args) {
        // Exit codes are a byte; a program killed by a signal has none.
        Ok(status) => {
            if let Some(report) = &report {
                profile::show(report, checked);
            }
            ExitCode::from(status.code().unwrap_or(1) as u8)
        }
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound
                && checked.toolchain.target.os() == toolchain::Os::Web =>
        {
            let runner = som_driver::WASM_RUNNER;
            ui::diagnostic(
                &Diagnostic::error(msg![
                    "could not start ",
                    message::command(runner),
                    ", which runs programs built for the web"
                ])
                .with_hint(msg![
                    "install it (",
                    message::command("brew install node"),
                    ", or nodejs.org)"
                ]),
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            ui::error(format!("could not start the program: {e}"));
            ExitCode::FAILURE
        }
    }
}

/// Writes `std/c/<system>.som`, laid out as `som format` does, for each of `LIBC_TARGETS`.
#[cfg(debug_assertions)]
fn generate_libc(cc: String) -> ExitCode {
    let Some(std) = som_driver::stdlib::root() else {
        ui::error("could not find the standard library");
        return ExitCode::FAILURE;
    };
    let dir = std.join(toolchain::LIBC_BINDINGS_DIR);
    let scratch = std::env::temp_dir().join(format!("som-libc-{}", std::process::id()));
    let toolchains: Vec<Toolchain> = (toolchain::LIBC_TARGETS.iter())
        .map(|(_, triple)| Toolchain {
            cc: cc.clone(),
            target: Target::new(Some(*triple), None),
            library_dirs: Vec::new(),
            profiling: false,
            profile_only: None,
            stack: false,
            check_proofs: false,
            every_module: false,
        })
        .collect();
    let bindings = match som_driver::libc_bindings(&scratch, &toolchains) {
        Ok(bindings) => bindings,
        Err(e) => {
            ui::error(format!(
                "could not generate the C library's declarations: {e}"
            ));
            return ExitCode::FAILURE;
        }
    };
    let mut ok = std::fs::create_dir_all(&dir).is_ok();
    for ((os, _), text) in toolchain::LIBC_TARGETS.iter().zip(bindings) {
        let path = dir.join(format!("{}.{}", os.name(), toolchain::SOURCE_EXTENSION));
        let written = text
            .and_then(|text| {
                som_fmt::format(&text, &som_fmt::Options::default()).map_err(|e| e.to_string())
            })
            .and_then(|text| std::fs::write(&path, text).map_err(|e| e.to_string()));
        match written {
            Ok(()) => ui::success("wrote", message::path(path.display())),
            Err(e) => {
                ui::error(msg![
                    "could not generate ",
                    message::path(path.display()),
                    format!(": {e}")
                ]);
                ok = false;
            }
        }
    }
    let _ = std::fs::remove_dir_all(&scratch);
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
