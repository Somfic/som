//! Runs the real `som` binary.

use std::path::Path;
use std::process::{Command, Output};

const PROGRAM: &str = "fn main() -> i32 {\n    let x = 40;\n    x + 2\n}\n";

fn som(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_som"))
        .current_dir(dir)
        .env("SOM_TRUSTED", dir.join(".trusted"))
        .args(args)
        .output()
        .expect("som runs")
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.som"), PROGRAM).unwrap();
    dir
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn help_lists_commands_in_workflow_order() {
    let help = stdout(&som(Path::new("."), &["--help"]));
    let positions: Vec<usize> = ["  run ", "  test ", "  build ", "  check "]
        .iter()
        .map(|c| help.find(c).expect(c))
        .collect();
    assert!(positions.is_sorted(), "{help}");
}

#[test]
fn run_exits_with_the_programs_exit_code() {
    let dir = project();
    let out = som(dir.path(), &["run", "main.som"]);
    assert_eq!(out.status.code(), Some(42));
    // Only `som build` says what it built.
    assert!(!String::from_utf8_lossy(&out.stderr).contains("built"));
}

#[test]
fn a_failure_in_a_closure_names_the_function_its_written_in() {
    let dir = tempfile::tempdir().unwrap();
    let source = "use som::io\n\nfn hashed(x: u64) -> u64 {\n    let key = (v: u64) => v * 73856093\n    key(x)\n}\n\n\
                  fn main() -> i32 = hashed(io::args().len as u64 * 1000000000000000) as i32\n";
    std::fs::write(dir.path().join("main.som"), source).unwrap();
    let printed = stdout(&som(dir.path(), &["run", "main.som"]));
    assert!(
        printed.contains("failed at main.som:4:27 in a closure in hashed:"),
        "{printed}"
    );
}

/// With `--stack`, a failure says how the program got there, and `meta::stack()` gives the same.
#[test]
fn a_stack_is_known_only_with_the_flag() {
    let dir = tempfile::tempdir().unwrap();
    let source = "use som::io\nuse som::meta\n\n\
                  struct Noisy {}\n\
                  impl Drop for Noisy {\n    fn drop(&mut self) = io::println(\"{meta::stack().len} deep\")\n}\n\
                  fn check(n: i32) {\n    let _noisy = Noisy {}\n    assert(n < 3, \"too much\")\n}\n\
                  fn each<T>(all: &[T], f: fn(&T)) {\n    for x in all { f(x) }\n}\n\
                  fn main() {\n    each(&[1, 5], x => check(*x))\n}\n";
    std::fs::write(dir.path().join("main.som"), source).unwrap();
    let failed = "failed at main.som:10:5 in check: too much\n";
    let plain = stdout(&som(dir.path(), &["run", "main.som"]));
    assert_eq!(plain, format!("0 deep\n{failed}"));
    let traced = stdout(&som(dir.path(), &["run", "--stack", "main.som"]));
    let from = "  from main.som:16:24 in a closure in main\n  \
                from main.som:13:20 in each\n  \
                from main.som:16:5 in main\n";
    assert_eq!(traced, format!("6 deep\n{failed}{from}"));
}

/// A recursion's calls aren't all printed, and each thread has its own.
#[test]
fn a_deep_stack_is_cut_short_and_a_threads_is_its_own() {
    let dir = tempfile::tempdir().unwrap();
    let deep = "fn down(n: i32) -> i32 {\n    if n == 0 panic(\"bottom\")\n    if n > 500 { return 0 }\n    down(n - 1) + 1\n}\n\n\
                fn main() -> i32 = down(100)\n";
    std::fs::write(dir.path().join("main.som"), deep).unwrap();
    let printed = stdout(&som(dir.path(), &["run", "--stack", "main.som"]));
    assert_eq!(printed.lines().count(), 52, "{printed}");
    assert!(printed.ends_with("  and 51 more\n"), "{printed}");

    let threads = "use som::io\nuse som::meta\n\n\
                   fn depth() -> usize = meta::stack().len\n\n\
                   fn main() {\n    let mut total: usize = 0\n    \
                   for i in 0..50 {\n        let mut task = @task depth()\n        total = total +| task.finish()\n    }\n    \
                   io::println(\"{total >= 50} {depth()}\")\n}\n";
    std::fs::write(dir.path().join("main.som"), threads).unwrap();
    let printed = stdout(&som(dir.path(), &["run", "--stack", "main.som"]));
    assert_eq!(printed, "true 2\n");
}

#[test]
fn an_exact_filter_runs_only_the_test_called_that() {
    let dir = tempfile::tempdir().unwrap();
    let source = "@test\nfn adds() {}\n\n@test\nfn adds_twice() {}\n";
    std::fs::write(dir.path().join("main.som"), source).unwrap();
    let ran = |args: &[&str]| {
        let out = som(dir.path(), &[&["test", ".", "--filter", "adds"], args].concat());
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    assert!(ran(&[]).contains("2 passed, 0 failed"), "{}", ran(&[]));
    let exact = ran(&["--exact"]);
    assert!(exact.contains("ok      adds\n"), "{exact}");
    assert!(exact.contains("1 passed, 0 failed, 1 left out"), "{exact}");
}

/// `assert_recorded` makes its file on the first run, beside the test, and compares with it from then on.
#[test]
fn a_recording_is_made_once_and_compared_with_after() {
    let dir = tempfile::tempdir().unwrap();
    let ran = |x: &str| {
        let source = format!(
            "use som::recorded\n\n@test\nfn walks() {{\n    let mut now = recorded::Recording::new()\n    \
             now.row(\"neck\", &[{x}])\n    assert_recorded(&now, 0.01)\n}}\n"
        );
        std::fs::write(dir.path().join("main.som"), source).unwrap();
        let out = (std::process::Command::new(env!("CARGO_BIN_EXE_som")).current_dir(dir.path()))
            .args(["test", "main.som"])
            .env_remove("CI")
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    assert!(ran("0.5").contains("1 passed, 0 failed"));
    let kept = std::fs::read_to_string(dir.path().join("recorded/walks.txt")).unwrap();
    assert_eq!(kept, "neck: 0.5\n");
    assert!(ran("0.505").contains("1 passed, 0 failed"));
    let far = ran("0.6");
    assert!(far.contains("`neck`, number 0, is 0.6, recorded as 0.5"), "{far}");
}

/// A `?` or `fail` that fails a test is reported where it is; what it returns, at the test.
#[test]
fn a_test_fails_where_its_question_mark_is() {
    let dir = tempfile::tempdir().unwrap();
    let source = "fn save() -> ! { fail \"full\" }\n\n\
                  @test\nfn saves() {\n    let x = 1\n    save()?\n}\n\n\
                  @test\nfn returns_it() {\n    return save()\n}\n";
    std::fs::write(dir.path().join("main.som"), source).unwrap();
    let out = som(dir.path(), &["test", "main.som"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{stdout}");
    assert!(stdout.contains("failed at main.som:6:5 in saves: full"), "{stdout}");
    assert!(stdout.contains("failed at main.som:10:4 in returns_it: full"), "{stdout}");
}

#[test]
fn test_runs_each_test_and_fails_if_one_does() {
    let dir = tempfile::tempdir().unwrap();
    let source = "@test\nfn adds() {\n    assert(1 + 1 == 2);\n}\n\n\
                  @test\nfn subtracts() {\n    assert(2 - 1 == 0, \"off by one\");\n}\n\n\
                  fn main() -> i32 = 0;\n";
    std::fs::write(dir.path().join("main.som"), source).unwrap();
    let out = som(dir.path(), &["test", "main.som"]);
    assert_eq!(out.status.code(), Some(1));
    let printed = stdout(&out);
    assert!(printed.contains("ok      adds"), "{printed}");
    assert!(
        printed.contains("FAILED  subtracts (main.som:7)"),
        "{printed}"
    );
    assert!(printed.contains("off by one"), "{printed}");
    assert!(printed.contains("1 passed, 1 failed"), "{printed}");
}

#[test]
fn build_writes_an_executable_named_after_the_file() {
    let dir = project();
    assert!(som(dir.path(), &["build", "main.som"]).status.success());
    let status = Command::new(dir.path().join(".build/main")).status().unwrap();
    assert_eq!(status.code(), Some(42));
}

#[test]
fn emit_writes_stages_next_to_the_output() {
    let dir = project();
    let out = som(
        dir.path(),
        &[
            "build",
            "main.som",
            "-o",
            "app",
            "--emit",
            "tokens,ast,mir,c",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for ext in ["tokens", "ast", "mir", "c"] {
        assert!(
            dir.path().join(format!("app.{ext}")).exists(),
            "missing app.{ext}"
        );
    }
}

#[test]
fn emit_to_stdout_and_to_a_named_file() {
    let dir = project();
    let out = som(
        dir.path(),
        &["check", "main.som", "--emit", "mir=-,c=generated.c"],
    );
    assert!(
        stdout(&out).starts_with("fn main() -> i32 {"),
        "{}",
        stdout(&out)
    );
    assert!(dir.path().join("generated.c").exists());
}

#[test]
fn tokens_and_ast_are_written_even_when_checking_fails() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("bad.som"), "fn main() -> i32 { true }").unwrap();
    let out = som(dir.path(), &["check", "bad.som", "--emit", "ast=-,mir=-"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        stdout(&out),
        "module \"\"\n  fn main() -> i32\n    block\n      value\n        bool true\n"
    );
}

#[test]
fn unknown_stage_is_a_usage_error() {
    let dir = project();
    let out = som(dir.path(), &["build", "main.som", "--emit", "llvm"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("invalid value 'llvm'"), "{stderr}");
    // It says which stages there are.
    assert!(stderr.contains("tokens, ast, mir, c, wgsl"), "{stderr}");
}

#[test]
fn verbose_prints_the_c_compiler_command() {
    let dir = project();
    let out = som(dir.path(), &["build", "main.som", "-v", "--cc", "cc"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("cc -std=c11"));
}

#[test]
fn a_directory_program_builds_inside_itself() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("example")).unwrap();
    std::fs::write(dir.path().join("example/main.som"), PROGRAM).unwrap();
    let out = som(dir.path(), &["build", "example", "--emit", "c"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(dir.path().join("example/.build/example").is_file());
    assert!(dir.path().join("example/.build/example.c").is_file());
    // Building again works: the new files don't get in the way.
    assert!(som(dir.path(), &["build", "example"]).status.success());
}

#[test]
fn another_program_built_to_the_same_output_replaces_it() {
    let dir = tempfile::tempdir().unwrap();
    for (name, code) in [("one", 1), ("two", 2), ("one", 1)] {
        let file = format!("{name}.som");
        let source = format!("fn main() -> i32 = {code}\n");
        std::fs::write(dir.path().join(&file), source).unwrap();
        let built = som(dir.path(), &["build", &file, "-o", "out"]);
        assert!(built.status.success());
        let ran = Command::new(dir.path().join("out")).status().unwrap();
        assert_eq!(ran.code(), Some(code), "{name}");
    }
}

#[test]
fn output_that_is_a_directory_is_reported() {
    let dir = project();
    std::fs::create_dir(dir.path().join("out")).unwrap();
    let out = som(dir.path(), &["build", "main.som", "-o", "out"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("it is a directory"));
}

#[test]
fn a_missing_program_suggests_how_to_create_it() {
    let dir = tempfile::tempdir().unwrap();
    let out = som(dir.path(), &["build", "example"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("create `example.som`, or a directory `example/` with a `main.som` in it"),
        "{stderr}"
    );

    std::fs::write(dir.path().join("example.som"), PROGRAM).unwrap();
    let stderr =
        String::from_utf8_lossy(&som(dir.path(), &["check", "exmple"]).stderr).into_owned();
    assert!(stderr.contains("create `exmple.som`"), "{stderr}");
}

#[test]
fn a_path_missing_its_extension_suggests_the_file() {
    let dir = project();
    let stderr = String::from_utf8_lossy(&som(dir.path(), &["run", "main"]).stderr).into_owned();
    assert!(stderr.contains("did you mean `main.som`?"), "{stderr}");
}

#[test]
fn lsp_accepts_the_stdio_flag_editors_pass() {
    // With stdin closed straight away, the server starts and finds the session over.
    let out = Command::new(env!("CARGO_BIN_EXE_som"))
        .args(["lsp", "--stdio"])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn library_path_flag_is_searched() {
    let dir = project();
    std::fs::write(
        dir.path().join("main.som"),
        "extern \"nowhere_som_test\" { fn f(); }\nfn main() {}\n",
    )
    .unwrap();
    let out = som(dir.path(), &["check", "main.som"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("cannot find library `nowhere_som_test`")
    );

    let libs = dir.path().join("libs");
    std::fs::create_dir(&libs).unwrap();
    std::fs::write(libs.join("f.c"), "void f(void) {}\n").unwrap();
    let file = if cfg!(target_os = "macos") {
        "libnowhere_som_test.dylib"
    } else {
        "libnowhere_som_test.so"
    };
    assert!(
        Command::new("cc")
            .args(["-shared", "-fPIC", "-o"])
            .arg(libs.join(file))
            .arg(libs.join("f.c"))
            .status()
            .unwrap()
            .success()
    );
    let out = som(dir.path(), &["check", "main.som", "-L", "libs"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn a_package_only_a_module_of_another_uses_is_one_package() {
    // `eng`'s root uses nothing but its own module `eng::b`, which uses `base`; `ui` uses
    // `base` too. One `base`, so the program's `base::V` is the one both take: `eng` checked
    // without `base` before it had a `base` of its own, and the program's was that one.
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "packages/base/base.som",
        "pub struct V { pub x: i32 }\npub fn v() -> V = V { x: 42 }\n",
    );
    write("packages/eng/@package.som", "Package { name: \"eng\", uses: [local(\"../base\")] }\n");
    write("packages/eng/eng.som", "use eng::b\n");
    write(
        "packages/eng/b/b.som",
        "use base\npub fn take(v: base::V) -> i32 = v.x\n",
    );
    write("packages/ui/@package.som", "Package { name: \"ui\", uses: [local(\"../base\")] }\n");
    write(
        "packages/ui/ui.som",
        "use base\npub fn show(v: base::V) -> i32 = v.x\n",
    );
    write(
        "program/@package.som",
        "Package {\n    name: \"program\"\n    uses: [local(\"../packages/base\"), local(\"../packages/eng\"), local(\"../packages/ui\")]\n}\n",
    );
    write(
        "program/main.som",
        "use base\nuse eng::b\nuse ui\nfn main() -> i32 = ui::show(base::v()) + b::take(base::v()) - 42\n",
    );
    let out = som(&dir.path().join("program"), &["run", "."]);
    assert_eq!(
        out.status.code(),
        Some(42),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn test_runs_the_tests_of_modules_nothing_uses() {
    let dir = project();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("shapes/round/round.som", "@test\nfn goes_round() { assert(1 == 1) }\n");
    // A program of its own, whose tests are its own.
    write("other/@package.som", "Package { name: \"other\" }\n");
    write("other/other.som", "@test\nfn of_another() { assert(1 == 2) }\n");
    let out = som(dir.path(), &["test", "."]);
    let said = format!("{}{}", stdout(&out), String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("shapes::round::goes_round") && !said.contains("of_another"), "{said}");
}

#[test]
fn a_package_on_its_own_goes_by_its_name_in_its_modules() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("@package.som", "Package { name: \"shelf\" }\n");
    write("shelf.som", "pub fn pick() -> i32 = 4\n");
    // Nothing of the package says `use shelf`.
    write(
        "inner/inner.som",
        "pub fn picked() -> i32 = shelf::pick()\n\n@test\nfn picks() { assert(picked() == 4) }\n",
    );
    let out = som(dir.path(), &["test", "."]);
    let said = format!("{}{}", stdout(&out), String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("shelf::inner::picks") && said.contains("1 passed, 0 failed"), "{said}");
}

#[test]
fn a_package_on_its_own_that_names_its_module_in_full_sees_what_its_files_share() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("@package.som", "Package { name: \"shelf\" }\n");
    write("book.som", "pub struct Book { pub pages: i32 }\nimpl Book { mod fn thick(&self) -> bool = .pages > 500 }\n");
    write(
        "shelf.som",
        "use shelf::inner\n\n@test\nfn fits() { assert(Book { pages: inner::most() }.thick()) }\n",
    );
    write("inner/inner.som", "pub fn most() -> i32 = 600\n");
    let out = som(dir.path(), &["test", "."]);
    let said = format!("{}{}", stdout(&out), String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("1 passed, 0 failed"), "{said}");
}

#[test]
fn package_prints_what_the_package_file_says_and_the_program_leaves_it_out() {
    let dir = project();
    let manifest = "fn mine(name: string) -> Dependency = git(\"github.com/x/\" + name, \"v1\")\n\n\
                    let base = [local(\"../anim\"), mine(\"json\")]\n\n\
                    Package {\n    name: \"tria\",\n    about: \"walks and\\nfalls\",\n    uses: base,\n}\n";
    std::fs::write(dir.path().join("@package.som"), manifest).unwrap();
    let out = som(dir.path(), &["package"]);
    assert_eq!(
        stdout(&out),
        "name tria\nabout walks and\nfalls\nuses ../anim\nuses github.com/x/json at v1 (not locked yet)\n",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // Its loose statements are its own, not the program's `main`.
    let alone = "let name = \"tria\"\n\nPackage { name }\n";
    std::fs::write(dir.path().join("@package.som"), alone).unwrap();
    assert_eq!(som(dir.path(), &["run", "."]).status.code(), Some(42));
}

#[test]
fn a_package_file_ends_in_a_package_and_uses_only_the_standard_library() {
    let dir = tempfile::tempdir().unwrap();
    let error = |manifest: &str| {
        std::fs::write(dir.path().join("@package.som"), manifest).unwrap();
        let out = som(dir.path(), &["package"]);
        assert_eq!(out.status.code(), Some(1));
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    assert!(error("42\n").contains("expected `Package`"));
    for manifest in ["", "fn f() -> i32 = 1\n", "let p = Package { name: \"x\" };\n"] {
        let printed = error(manifest);
        assert!(printed.contains("doesn't end in a `Package`"), "{manifest:?}: {printed}");
    }
    let used = error("use json\n\nPackage { name: \"x\" }\n");
    assert!(used.contains("can only use the standard library"), "{used}");
}

#[test]
fn a_program_uses_the_packages_its_package_file_names() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("app/@package.som", "Package { name: \"app\"\n    uses: [local(\"../shapes-lib\")] }\n");
    write("app/main.som", "use shapes\n\nfn main() -> i32 = shapes::area(6, 7)\n");
    // Named by its own `@package.som`, not its folder; and using a package of its own.
    write("shapes-lib/@package.som", "Package { name: \"shapes\"\n    uses: [local(\"../geometry\")] }\n");
    write("shapes-lib/shapes.som", "use geometry\n\npub fn area(w: i32, h: i32) -> i32 = geometry::times(w, h)\n");
    write("geometry/geometry.som", "pub fn times(a: i32, b: i32) -> i32 = a * b\n");
    let out = som(&dir.path().join("app"), &["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));

    write("app/@package.som", "Package { name: \"app\"\n    uses: [local(\"../nowhere\")] }\n");
    let out = som(&dir.path().join("app"), &["run", "."]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(printed.contains("cannot find folder `../nowhere`"), "{printed}");
}

#[test]
fn a_git_package_is_used_from_the_folder_a_local_file_says() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let uses = |name: &str, used: &str| {
        format!("Package {{ name: \"{name}\"\n    uses: [{used}] }}\n")
    };
    let shapes = "git(\"example.invalid/me/shapes\", \"main\")";
    let boxes = "git(\"example.invalid/me/libs/boxes\", \"main\")";
    let area = |more: i32| format!("pub fn area(w: i32, h: i32) -> i32 = w * h + {more}\n");
    let fetched = |repo: &str| format!("cache/git/example.invalid/me/{repo}/{commit}");
    write(&format!("{}/shapes.som", fetched("shapes")), &area(0));
    write(&format!("{}/@package.som", fetched("shapes")), "Package { name: \"shapes\" }\n");
    // Another git package that uses it too: the program has one `shapes`, wherever it's from.
    write(&format!("{}/boxes/@package.som", fetched("libs")), &uses("boxes", shapes));
    write(
        &format!("{}/boxes/boxes.som", fetched("libs")),
        "use shapes\n\npub fn twice(w: i32, h: i32) -> i32 = shapes::area(w, h) * 2\n",
    );
    write("work/app/@package.som", &uses("app", &format!("{shapes}, {boxes}")));
    write(
        "work/app/main.som",
        "use shapes\nuse boxes\n\nfn main() -> i32 = shapes::area(2, 5) + boxes::twice(2, 5)\n",
    );
    let lock = format!("example.invalid/me/libs main {commit}\nexample.invalid/me/shapes main {commit}\n");
    write("work/app/@package.lock", &lock);
    write("mine/shapes/shapes.som", &area(1));
    write("mine/shapes/@package.som", "Package { name: \"shapes\" }\n");
    let som = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_som"))
            .current_dir(dir.path().join("work/app"))
            .env("SOM_CACHE", dir.path().join("cache"))
            .args(args)
            .output()
            .expect("som runs")
    };
    let gives = |code: i32| {
        let out = som(&["run", "."]);
        assert_eq!(out.status.code(), Some(code), "{}", String::from_utf8_lossy(&out.stderr));
    };
    gives(30);

    // In a folder above the program, and relative to where it is itself.
    write("work/@package.local", "# mine\nexample.invalid/me/shapes ../mine/shapes\n");
    gives(33);
    let printed = String::from_utf8_lossy(&som(&["package"]).stdout).into_owned();
    assert!(printed.contains("uses example.invalid/me/shapes from ") && printed.contains("@package.local"), "{printed}");
    let kept = std::fs::read_to_string(dir.path().join("work/app/@package.lock")).unwrap();
    assert_eq!(kept, lock);

    // Without it, what the lock says again, though no source file changed.
    std::fs::remove_file(dir.path().join("work/@package.local")).unwrap();
    gives(30);

    write("work/@package.local", "example.invalid/me/shapes ../nowhere\n");
    let out = som(&["check", "."]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && printed.contains("cannot find folder `../nowhere`"), "{printed}");
}

#[test]
fn a_program_is_built_again_when_its_lock_says_another_commit() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let commits = ["0123456789abcdef0123456789abcdef01234567", "89abcdef0123456789abcdef0123456789abcdef"];
    for (commit, gives) in commits.iter().zip([7, 8]) {
        write(
            &format!("cache/git/example.invalid/me/shapes/{commit}/shapes.som"),
            &format!("pub fn sides() -> i32 = {gives}\n"),
        );
        write(&format!("cache/git/example.invalid/me/shapes/{commit}/@package.som"), "Package { name: \"shapes\" }\n");
    }
    write(
        "app/@package.som",
        "Package { name: \"app\"\n    uses: [git(\"example.invalid/me/shapes\", \"main\")] }\n",
    );
    write("app/main.som", "use shapes\n\nfn main() -> i32 = shapes::sides()\n");
    for (commit, gives) in commits.iter().zip([7, 8]) {
        write("app/@package.lock", &format!("example.invalid/me/shapes main {commit}\n"));
        let out = Command::new(env!("CARGO_BIN_EXE_som"))
            .current_dir(dir.path().join("app"))
            .env("SOM_CACHE", dir.path().join("cache"))
            .args(["run", "."])
            .output()
            .expect("som runs");
        assert_eq!(out.status.code(), Some(gives), "{}", String::from_utf8_lossy(&out.stderr));
    }
}

#[test]
fn a_git_package_is_used_at_the_commit_its_lock_says_without_fetching_it() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let commit = "0123456789abcdef0123456789abcdef01234567";
    // Fetched before: a host that can't be reached shows nothing is fetched again.
    write(
        &format!("cache/git/example.invalid/me/libs/{commit}/shapes/shapes.som"),
        "pub fn area(w: i32, h: i32) -> i32 = w * h\n",
    );
    write(
        "app/@package.som",
        "Package { name: \"app\"\n    uses: [git(\"example.invalid/me/libs/shapes\", \"main\")] }\n",
    );
    write("app/main.som", "use shapes\n\nfn main() -> i32 = shapes::area(6, 7)\n");
    let lock = format!("example.invalid/me/libs main {commit}\n");
    write("app/@package.lock", &lock);
    let som = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_som"))
            .current_dir(dir.path().join("app"))
            .env("SOM_CACHE", dir.path().join("cache"))
            .args(args)
            .output()
            .expect("som runs")
    };
    let out = som(&["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));

    // Updating asks the host, which can't be reached: the lock is left as it was.
    let out = som(&["package", "update"]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && printed.contains("cannot reach `example.invalid/me/libs`"), "{printed}");
    let kept = std::fs::read_to_string(dir.path().join("app/@package.lock")).unwrap();
    assert!(kept.contains(&lock), "{kept}");

    let out = som(&["package"]);
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(printed.contains("uses example.invalid/me/libs/shapes at main (0123456789)"), "{printed}");

    // Only the packages named, and only ones it uses.
    let out = som(&["package", "update", "circles"]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && printed.contains("there's no package `circles`") && printed.contains("it uses shapes"), "{printed}");
    let out = som(&["package", "update", "shapes"]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && printed.contains("cannot reach"), "{printed}");
    let kept = std::fs::read_to_string(dir.path().join("app/@package.lock")).unwrap();
    assert!(kept.contains(&lock), "{kept}");
}

#[test]
fn a_package_builds_what_its_package_file_says_before_the_program_is_built() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    // Each package's first, from its own folder, and after the packages it uses.
    write(
        "app/@package.som",
        "Package { name: \"app\"\n    uses: [local(\"../shapes\")]\n    build: [run(\"sh\", [\"-c\", \"echo app >> ../log\"])] }\n",
    );
    write("app/main.som", "use shapes\n\nfn main() -> i32 = shapes::area(6, 7)\n");
    write(
        "shapes/@package.som",
        "Package { name: \"shapes\"\n    build: [run(\"sh\", [\"-c\", \"echo shapes >> ../log\"]), run(\"sh\", [\"-c\", \"echo $0 >> ../log\", \"two words\"])] }\n",
    );
    write("shapes/shapes.som", "pub fn area(w: i32, h: i32) -> i32 = w * h\n");
    let log = dir.path().join("log");

    // Nothing is, until it's trusted, the program's own too: checking needs what it makes, so it asks as well.
    for command in ["run", "check"] {
        let out = som(&dir.path().join("app"), &[command, "."]);
        let printed = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && printed.contains("runs      sh -c \"echo app"), "{printed}");
        assert!(printed.contains(&format!("`som {command} --trust`")), "{printed}");
        assert!(!log.exists());
    }

    let out = som(&dir.path().join("app"), &["run", "--trust", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(&log).unwrap(), "shapes\ntwo words\napp\n");
}

#[test]
fn a_build_that_fails_says_what_it_printed() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.som"), PROGRAM).unwrap();
    std::fs::write(
        dir.path().join("@package.som"),
        "Package { name: \"app\"\n    build: [run(\"sh\", [\"-c\", \"echo no compiler >&2; exit 3\"])] }\n",
    )
    .unwrap();
    let out = som(dir.path(), &["run", "--trust", "."]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{printed}");
    assert!(printed.contains("failed (exit status: 3)") && printed.contains("no compiler"), "{printed}");
}

#[test]
fn the_c_a_build_makes_is_compiled_in_the_same_build() {
    let (dir, app) = c_package(&[("answer.h", "int demo_answer(void);\n")], "");
    let commit = dir.path().join("cache/git/example.invalid/me/libs/0123456789abcdef0123456789abcdef01234567");
    let package = |makes: &str| {
        let text = format!(
            "Package {{ name: \"app\"\n    uses: [Dependency::Extern {{ url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", header: \"answer.h\", sources: [\"gen/*.c\"], glue: [\"glue.c\"] }}]\n    build: [run(\"sh\", [\"make.sh\"])] }}\n"
        );
        std::fs::write(app.join("@package.som"), text).unwrap();
        std::fs::write(app.join("make.sh"), makes).unwrap();
    };
    std::fs::write(app.join("main.som"), "use demo\n\nfn main() -> i32 = demo::demo_answer()\n").unwrap();

    // What isn't there once it ran is said, and which.
    package("true\n");
    let out = run_with_cache(&dir, &app, &["run", "."]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && printed.contains("cannot find file `glue.c`"), "{printed}");
    assert!(printed.contains("no file matches `gen/*.c`"), "{printed}");

    // Both a file beside the package and one in the repository.
    package(&format!(
        "mkdir -p '{0}/gen'\necho 'int glue(void); int demo_answer(void) {{ return glue() + 2; }}' > '{0}/gen/answer.c'\necho 'int glue(void) {{ return 40; }}' > glue.c\n",
        commit.display()
    ));
    let out = run_with_cache(&dir, &app, &["run", "."]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(42), "{printed}");

    // The plan is in the order it's run.
    let out = som_with_cache(&dir, &app, &["build", "--plan", "."]);
    let plan = String::from_utf8_lossy(&out.stdout);
    let at = |verb: &str| plan.find(verb).unwrap_or_else(|| panic!("no `{verb}` in {plan}"));
    assert!(at("runs  ") < at("compiles  "), "{plan}");
}

#[test]
fn a_library_named_as_a_package_that_is_used_is_an_error() {
    let c = "Dependency::Extern { url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", header: \"answer.h\", sources: [\"answer.c\"] }";
    let (dir, app) = c_package(&ANSWER, &format!("local(\"../demo\"), {c}"));
    let demo = dir.path().join("demo");
    std::fs::create_dir_all(&demo).unwrap();
    std::fs::write(demo.join("demo.som"), "pub fn answer() -> i32 = 42\n").unwrap();
    std::fs::write(app.join("main.som"), "use demo\n\nfn main() -> i32 = demo::answer()\n").unwrap();
    let out = run_with_cache(&dir, &app, &["check", "."]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && printed.contains("`demo` is a package it uses too"), "{printed}");

    // A package's own library can have its name: only the package itself says `use demo` for it.
    std::fs::write(demo.join("@package.som"), format!("Package {{ name: \"demo\"\n    uses: [{c}] }}\n")).unwrap();
    std::fs::write(demo.join("demo.som"), "pub use demo\n").unwrap();
    std::fs::write(app.join("@package.som"), "Package { name: \"app\"\n    uses: [local(\"../demo\")] }\n").unwrap();
    std::fs::write(app.join("main.som"), "use demo\n\nfn main() -> i32 = demo::demo_answer()\n").unwrap();
    let out = run_with_cache(&dir, &app, &["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn what_a_package_runs_is_shown_and_not_run_until_it_is_trusted() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let commits = ["0123456789abcdef0123456789abcdef01234567", "123456789abcdef0123456789abcdef012345678"];
    let fetched = |n: usize| format!("cache/git/example.invalid/me/libs/{}/shapes", commits[n]);
    for n in 0..2 {
        write(&format!("{}/shapes.som", fetched(n)), "pub fn area(w: i32, h: i32) -> i32 = w * h\n");
        write(&format!("{}/@package.som", fetched(n)), "Package { name: \"shapes\"\n    build: [run(\"touch\", [\"built\"])] }\n");
    }
    let built = |n: usize| dir.path().join(fetched(n)).join("built").exists();
    let at = |n: usize| write("app/@package.lock", &format!("example.invalid/me/libs main {}\n", commits[n]));
    write("app/@package.som", "Package { name: \"app\"\n    uses: [git(\"example.invalid/me/libs/shapes\", \"main\")] }\n");
    write("app/main.som", "use shapes\n\nfn main() -> i32 = shapes::area(6, 7)\n");
    at(0);
    let app = dir.path().join("app");
    let refused = |with: &[&str]| {
        let out = som_with_cache(&dir, &app, &["run", "."]);
        let printed = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{printed}");
        for with in with {
            assert!(printed.contains(with), "no `{with}` in {printed}");
        }
    };
    let runs = |args: &[&str]| {
        let out = som_with_cache(&dir, &app, args);
        assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
    };
    refused(&["shapes  example.invalid/me/libs/shapes at 01234567, used by app", "runs      touch built at 01234567", "`som run --trust`"]);
    let plan = stdout(&som_with_cache(&dir, &app, &["build", "--plan"]));
    assert!(plan.contains("touch built") && !plan.contains("(trusted)"), "{plan}");
    assert!(!built(0));

    runs(&["run", "--trust", "."]);
    assert!(built(0));
    // It's kept, for the next time.
    runs(&["run", "."]);
    let plan = stdout(&som_with_cache(&dir, &app, &["build", "--plan"]));
    assert!(plan.contains("(trusted)"), "{plan}");

    // The same command can do something else at another commit.
    at(1);
    refused(&["- runs      touch built at 01234567", "+ runs      touch built at 12345678"]);
    assert!(!built(1));
    runs(&["run", "--trust", "."]);
    // Both are trusted: two programs can use two of them.
    at(0);
    runs(&["run", "."]);
}

#[test]
fn a_package_that_only_compiles_c_is_asked_about_when_how_it_does_changes() {
    let (dir, app) = c_package(&ANSWER, "git(\"example.invalid/me/wrap\", \"main\")");
    let wrap = |n: usize, flags: &str| {
        let commit = format!("{n:040}");
        let folder = dir.path().join(format!("cache/git/example.invalid/me/wrap/{commit}"));
        std::fs::create_dir_all(&folder).unwrap();
        let code = format!("Dependency::Extern {{ url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", header: \"answer.h\", sources: [\"answer.c\"], flags: [{flags}] }}");
        std::fs::write(folder.join("@package.som"), format!("Package {{ name: \"wrap\"\n    uses: [{code}] }}\n")).unwrap();
        std::fs::write(folder.join("wrap.som"), "use demo\n\npub fn answer() -> i32 = demo::demo_answer()\n").unwrap();
        let libs = "example.invalid/me/libs main 0123456789abcdef0123456789abcdef01234567";
        std::fs::write(app.join("@package.lock"), format!("{libs}\nexample.invalid/me/wrap main {commit}\n")).unwrap();
    };
    std::fs::write(app.join("main.som"), "use wrap\n\nfn main() -> i32 = wrap::answer()\n").unwrap();
    let run = |args: &[&str]| {
        let out = som_with_cache(&dir, &app, args);
        (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    wrap(1, "\"-O2\"");
    let (code, printed) = run(&["run", "."]);
    assert!(code == Some(1) && printed.contains("compiles  demo of example.invalid/me/libs at 01234567: answer.c"), "{printed}");
    assert!(printed.contains("1 file with ") && !printed.contains("! "), "{printed}");
    let (code, printed) = run(&["run", "--trust", "."]);
    assert_eq!(code, Some(42), "{printed}");

    // Another commit of the package that compiles the same, the same way.
    wrap(2, "\"-O2\"");
    let (code, printed) = run(&["run", "."]);
    assert_eq!(code, Some(42), "{printed}");

    wrap(3, "\"-O2\", \"-fplugin=./x.so\"");
    let (code, printed) = run(&["run", "."]);
    assert!(code == Some(1) && printed.contains("- flags     of demo: -O2\n"), "{printed}");
    assert!(printed.contains("+ flags     of demo: -O2 -fplugin=./x.so") && printed.contains("! -fplugin=./x.so"), "{printed}");
    assert!(!printed.contains("compiles"), "only what changed is shown: {printed}");
}

#[test]
fn a_library_that_has_to_be_installed_is_said_by_the_package_that_uses_it() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let app = dir.path().join("app");
    let sound = |uses: &str| write("sound/@package.som", &format!("Package {{ name: \"sound\"\n    uses: [{uses}] }}\n"));
    let fails = |with: &str| {
        let out = som(&app, &["check", "."]);
        let printed = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && printed.contains(with), "{printed}");
    };
    write("app/@package.som", "Package { name: \"app\"\n    uses: [local(\"../sound\"), system(\"other\")] }\n");
    write("app/main.som", "use sound\n\nfn main() { sound::play() }\n");

    // One that isn't installed, by its header and then by itself.
    sound("Dependency::System { name: \"nowhere\", header: \"no/where.h\", library: \"Nowhere\", brew: \"no-where\" }");
    write("sound/sound.som", "use nowhere\n\npub fn play() {}\n");
    fails("cannot find header `no/where.h`");
    fails("it has to be installed: `brew install no-where`");
    write("sound/sound.som", "extern \"Nowhere\" { fn hum() }\n\npub fn play() { hum() }\n");
    fails("cannot find library `Nowhere`");
    fails("it has to be installed: `brew install no-where`");

    assert_eq!(stdout(&som(&app, &["package", "system"])), "no-where\nother\n");
    assert_eq!(stdout(&som(&app, &["package", "../sound"])), "name sound\nuses system library nowhere\n");

    // One the package doesn't say.
    write("sound/sound.som", "use extern \"raylib\"\n\npub fn play() {}\n");
    fails("the package doesn't say it uses the library `raylib`");
    fails("add `system(\"raylib\")` to its `uses`");
    write("sound/sound.som", "use extern \"SDL3\" from \"SDL3/SDL.h\"\n\npub fn play() {}\n");
    fails("add `Dependency::System { name: \"SDL3\", header: \"SDL3/SDL.h\" }`");

    // Nor one that's fetched.
    let commit = "0123456789abcdef0123456789abcdef01234567";
    let fetched = format!("cache/git/example.invalid/me/hum/{commit}");
    write(&format!("{fetched}/@package.som"), "Package { name: \"hum\" }\n");
    write(&format!("{fetched}/hum.som"), "use extern \"nowhere\"\n\npub fn hum() {}\n");
    write("hums/@package.som", &format!("Package {{ name: \"hums\"\n    uses: [git(\"example.invalid/me/hum\", \"{commit}\")] }}\n"));
    write("hums/main.som", "use hum\n\nfn main() { hum::hum() }\n");
    let out = run_with_cache(&dir, &dir.path().join("hums"), &["check", "."]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && printed.contains("doesn't say it uses the library `nowhere`"), "{printed}");

    // `use` names it, and `brew install` is given it: no option of that.
    sound("system(\"no-where\")");
    fails("`use` can't say `no-where`");
    sound("Dependency::System { name: \"nowhere\", brew: \"--force\" }");
    fails("Homebrew has nothing called `--force`");
}

/// A registry, in a git repository of its own, with `packages/<name>` as each of `files` says.
fn registry(dir: &Path, files: &[(&str, &str)]) {
    let git = |args: &[&str]| {
        let done = Command::new("git").current_dir(dir).args(args).output().expect("git runs");
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    };
    std::fs::create_dir_all(dir.join("packages")).unwrap();
    git(&["init", "--quiet", "-b", "main"]);
    for (name, text) in files {
        std::fs::write(dir.join("packages").join(name), text).unwrap();
    }
    git(&["add", "."]);
    git(&["-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "--quiet", "-m", "index"]);
}

#[test]
fn a_package_of_the_registry_is_the_lowest_version_that_does_for_all_that_use_it() {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let commit = |n: usize| format!("{n:040}");
    // Fetched before, each version of `shapes` with another answer: the host can't be reached.
    for n in 1..=4 {
        let at = format!("cache/git/example.invalid/me/shapes/{}", commit(n));
        write(&format!("{at}/@package.som"), "Package { name: \"shapes\" }\n");
        write(&format!("{at}/shapes.som"), &format!("pub fn sides() -> i32 = {n}\n"));
    }
    let lines = format!("cache/git/example.invalid/me/lines/{}", commit(9));
    write(&format!("{lines}/@package.som"), "Package { name: \"lines\"\n    uses: [package(\"shapes\", \"0.1.1\")] }\n");
    write(&format!("{lines}/lines.som"), "use shapes\n\npub fn twice() -> i32 = shapes::sides() * 10\n");
    let shapes = |to: usize| {
        let versions = ["0.1.0", "0.1.1", "0.1.2", "0.2.0"];
        let all = versions.iter().enumerate().filter(|(i, _)| *i < to || *i == 3);
        let all: String = all.map(|(i, v)| format!("{v} {}\n", commit(i + 1))).collect();
        format!("repository example.invalid/me/shapes\n{all}")
    };
    let index = dir.path().join("index");
    let of_lines = format!("repository example.invalid/me/lines\n0.1.0 {}\n", commit(9));
    registry(&index, &[("shapes", &shapes(2)), ("lines", &of_lines)]);

    let uses = |uses: &str| write("app/@package.som", &format!("Package {{ name: \"app\"\n    uses: [{uses}] }}\n"));
    let som = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_som"))
            .current_dir(dir.path().join("app"))
            .env("SOM_CACHE", dir.path().join("cache"))
            .env("SOM_REGISTRY", &index)
            .args(args)
            .output()
            .expect("som runs")
    };
    let runs = |gives: i32| {
        let out = som(&["run", "."]);
        assert_eq!(out.status.code(), Some(gives), "{}", String::from_utf8_lossy(&out.stderr));
    };
    let fails = |args: &[&str], with: &str| {
        let out = som(args);
        let printed = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && printed.contains(with), "{printed}");
    };

    uses("package(\"shapes\", \"0.1\")");
    write("app/main.som", "use shapes\n\nfn main() -> i32 = shapes::sides()\n");
    runs(1);

    // `lines` needs a newer one, and is found after it: both get that.
    uses("package(\"shapes\", \"0.1\"), package(\"lines\", \"0.1\")");
    write("app/main.som", "use shapes\nuse lines\n\nfn main() -> i32 = lines::twice() + shapes::sides()\n");
    runs(22);
    let lock = std::fs::read_to_string(dir.path().join("app/@package.lock")).unwrap();
    assert!(lock.contains(&format!("example.invalid/me/shapes v0.1.1 {} shapes\n", commit(2))), "{lock}");
    assert!(!lock.contains("v0.1.0 0000000000000000000000000000000000000001"), "{lock}");

    // A newer version is used once asked for, but not one that may break the program.
    registry(&index, &[("shapes", &shapes(3))]);
    runs(22);
    let out = som(&["package", "update"]);
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && printed.contains("shapes: 0.1.1 -> 0.1.2"), "{printed}");
    runs(33);
    let out = som(&["package"]);
    let printed = String::from_utf8_lossy(&out.stdout);
    assert!(printed.contains("uses shapes 0.1 (0.1.2)"), "{printed}");

    // Without the registry, what's locked is all it needs.
    std::fs::remove_dir_all(dir.path().join("cache/registry")).unwrap();
    std::fs::rename(&index, dir.path().join("away")).unwrap();
    runs(33);
    std::fs::rename(dir.path().join("away"), &index).unwrap();

    uses("package(\"shapes\", \"0.2\"), package(\"lines\", \"0.1\")");
    fails(&["check", "."], "a program has one version of a package");

    // What's locked counts only while something asks for it, or for one it does for.
    write("app/main.som", "use shapes\n\nfn main() -> i32 = shapes::sides()\n");
    let locked = |version: &str, n: usize| {
        let lock = std::fs::read_to_string(dir.path().join("app/@package.lock")).unwrap();
        let of_shapes: Vec<&str> = lock.lines().filter(|l| l.ends_with(" shapes")).collect();
        assert_eq!(of_shapes, [format!("example.invalid/me/shapes v{version} {} shapes", commit(n))], "{lock}");
    };
    uses("package(\"shapes\", \"0.1\")");
    runs(3);
    uses("package(\"shapes\", \"0.2\")");
    runs(4);
    locked("0.2.0", 4);
    uses("package(\"shapes\", \"0.1.2\")");
    let out = som(&["package", "update", "shapes"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    locked("0.1.2", 3);
    runs(3);

    // One update goes all the way: for another line than what's locked, for one not locked yet, and for one that's only
    // there because another package uses it.
    uses("package(\"shapes\", \"0.2\")");
    runs(4);
    let updates = |args: &[&str]| {
        let out = som(&[&["package", "update"], args].concat());
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        locked("0.1.2", 3);
    };
    uses("package(\"shapes\", \"0.1\")");
    updates(&["shapes"]);
    std::fs::remove_file(dir.path().join("app/@package.lock")).unwrap();
    updates(&[]);
    std::fs::remove_file(dir.path().join("app/@package.lock")).unwrap();
    uses("package(\"lines\", \"0.1\")");
    write("app/main.som", "use lines\n\nfn main() -> i32 = lines::twice()\n");
    updates(&[]);
    runs(30);
    write("app/main.som", "use shapes\n\nfn main() -> i32 = shapes::sides()\n");
    uses("package(\"shape\", \"0.1\")");
    fails(&["check", "."], "the registry has no package `shape`");
    fails(&["check", "."], "━━━━━━━ did you mean `shapes`?");
    fails(&["check", "."], "./@package.som:2:20");
    uses("package(\"shapes\", \"0.3\")");
    std::fs::remove_file(dir.path().join("app/@package.lock")).unwrap();
    fails(&["check", "."], "━━━━━ the newest is 0.2.0");
}

/// A fetched repository of C, in the cache where a lock that says its commit finds it: a host that
/// can't be reached shows nothing is fetched again.
fn c_package(files: &[(&str, &str)], uses: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let write = |path: &str, text: &str| {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    let commit = "0123456789abcdef0123456789abcdef01234567";
    for (file, text) in files {
        write(&format!("cache/git/example.invalid/me/libs/{commit}/{file}"), text);
    }
    write("app/@package.som", &format!("Package {{ name: \"app\"\n    uses: [{uses}] }}\n"));
    write("app/@package.lock", &format!("example.invalid/me/libs main {commit}\n"));
    let app = dir.path().join("app");
    (dir, app)
}

/// `som` with what it runs trusted, but where that's what is tested.
fn run_with_cache(dir: &tempfile::TempDir, app: &Path, args: &[&str]) -> Output {
    let mut args = args.to_vec();
    if matches!(args[0], "run" | "build" | "check") {
        args.insert(1, "--trust");
    }
    som_with_cache(dir, app, &args)
}

fn som_with_cache(dir: &tempfile::TempDir, app: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_som"))
        .current_dir(app)
        .env("SOM_CACHE", dir.path().join("cache"))
        .env("SOM_TRUSTED", dir.path().join("trusted"))
        .args(args)
        .output()
        .expect("som runs")
}


const ANSWER: [(&str, &str); 3] = [
    ("answer.c", "#include \"answer.h\"\nint demo_answer(void) { return DEMO_BASE + 2; }\n"),
    ("answer.h", "#define DEMO_BASE 40\nint demo_answer(void);\n"),
    ("unused.c", "this is not C, and it isn't in `sources`\n"),
];

#[test]
fn c_code_of_a_git_repository_is_compiled_with_the_package_and_linked() {
    let (dir, app) = c_package(
        &ANSWER,
        "Dependency::Extern { url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", sources: [\"*.c\"], skip: [\"unused.c\"] }",
    );
    std::fs::write(app.join("main.som"), "use extern \"demo\" from \"answer.h\"\n\nfn main() -> i32 = demo::demo_answer()\n").unwrap();
    let out = run_with_cache(&dir, &app, &["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(app.join(".build/extern/demo/libdemo.a").is_file());

    // Run again: nothing is compiled that didn't change, and it still runs.
    let object = app.join(".build/extern/demo/obj/repo0_answer.c.o");
    let made = std::fs::metadata(&object).unwrap().modified().unwrap();
    let out = run_with_cache(&dir, &app, &["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::metadata(&object).unwrap().modified().unwrap(), made);

    // For another system it's compiled apart, and what's made for this one stays.
    let out = run_with_cache(&dir, &app, &["build", "--target", "web", "."]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(app.join(".build/extern/demo/wasm32-wasi/libdemo.a").is_file());
    assert_eq!(std::fs::metadata(&object).unwrap().modified().unwrap(), made);

    // Checking makes it too, as the program is checked against it.
    std::fs::remove_dir_all(app.join(".build/extern/demo/obj")).unwrap();
    std::fs::remove_file(app.join(".build/extern/demo/libdemo.a")).unwrap();
    let out = run_with_cache(&dir, &app, &["check", "."]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(app.join(".build/extern/demo/libdemo.a").is_file());
}

#[test]
fn a_package_checked_before_its_c_library_is_made_finds_it_once_it_is() {
    let (dir, app) = c_package(&ANSWER, "local(\"../lib\")");
    let lib = dir.path().join("lib");
    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(
        lib.join("@package.som"),
        "Package { name: \"lib\"\n    uses: [Dependency::Extern { url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", header: \"answer.h\", sources: [\"answer.c\"] }] }\n",
    )
    .unwrap();
    std::fs::write(lib.join("lib.som"), "use demo\n\npub fn answer() -> i32 = demo::demo_answer()\n").unwrap();
    std::fs::write(app.join("main.som"), "use lib\n\nfn main() -> i32 = lib::answer()\n").unwrap();
    // This compiles nothing, as an editor doesn't, and keeps the package as it was checked.
    let out = run_with_cache(&dir, &app, &["api", "."]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && printed.contains("it isn't built yet"), "{printed}");
    let out = run_with_cache(&dir, &app, &["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn the_package_s_own_c_is_compiled_with_what_it_is_built_with() {
    let (dir, app) = c_package(
        &ANSWER,
        "Dependency::Extern { url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", sources: [\"answer.c\"], glue: [\"glue.c\"] }",
    );
    std::fs::write(app.join("glue.c"), "#include \"answer.h\"\n#include \"glue.h\"\nint glue_answer(void) { return demo_answer(); }\n").unwrap();
    std::fs::write(app.join("glue.h"), "int glue_answer(void);\n").unwrap();
    std::fs::write(app.join("main.som"), "use extern \"demo\" from \"glue.h\"\n\nfn main() -> i32 = demo::glue_answer()\n").unwrap();
    let out = run_with_cache(&dir, &app, &["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn c_code_is_patched_in_a_copy_and_a_compile_error_says_what_it_printed() {
    let (dir, app) = c_package(
        &ANSWER,
        "Dependency::Extern { url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", sources: [\"answer.c\"], patches: [\"base.patch\"] }",
    );
    std::fs::write(app.join("main.som"), "use extern \"demo\" from \"answer.h\"\n\nfn main() -> i32 = demo::demo_answer()\n").unwrap();
    let patch = |from: &str, to: &str| {
        std::fs::write(
            app.join("base.patch"),
            format!("diff --git a/answer.h b/answer.h\n--- a/answer.h\n+++ b/answer.h\n@@ -1,2 +1,2 @@\n-#define DEMO_BASE {from}\n+#define DEMO_BASE {to}\n int demo_answer(void);\n"),
        )
        .unwrap();
    };
    patch("40", "41");
    // Patched by the first that needs it, here one that's given the folder as `.`.
    let out = run_with_cache(&dir, &app, &["package", "system", "."]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let out = run_with_cache(&dir, &app, &["run", "."]);
    assert_eq!(out.status.code(), Some(43), "{}", String::from_utf8_lossy(&out.stderr));
    // What's fetched is as it was.
    let fetched = dir.path().join("cache/git/example.invalid/me/libs/0123456789abcdef0123456789abcdef01234567/answer.h");
    assert!(std::fs::read_to_string(fetched).unwrap().contains("DEMO_BASE 40"));

    // C that doesn't compile: what the compiler said.
    std::fs::write(app.join("base.patch"), "").unwrap();
    std::fs::write(app.join("@package.som"), "Package { name: \"app\"\n    uses: [Dependency::Extern { url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", sources: [\"unused.c\"] }] }\n").unwrap();
    let out = run_with_cache(&dir, &app, &["run", "."]);
    let printed = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success() && printed.contains("unused.c") && printed.contains("error"), "{printed}");
}

#[test]
fn c_plus_plus_is_compiled_by_its_extension_and_linked_with_its_runtime() {
    let (dir, app) = c_package(
        &[
            (
                "sum.cpp",
                "#include <vector>\n#include \"sum.h\"\nextern \"C\" int demo_sum(void) {\n    std::vector<int> parts{40, 2};\n    int total = 0;\n    for (int part : parts) total += part;\n    return total;\n}\n",
            ),
            ("sum.h", "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint demo_sum(void);\n#ifdef __cplusplus\n}\n#endif\n"),
        ],
        "Dependency::Extern { url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", sources: [\"*.cpp\"], flags: [\"-std=c++17\"] }",
    );
    std::fs::write(app.join("main.som"), "use extern \"demo\" from \"sum.h\"\n\nfn main() -> i32 = demo::demo_sum()\n").unwrap();
    let out = run_with_cache(&dir, &app, &["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn c_code_a_package_is_built_with_is_used_by_its_name_with_the_header_it_says() {
    let (dir, app) = c_package(
        &ANSWER,
        "Dependency::Extern { url: \"example.invalid/me/libs\", at: \"main\", name: \"demo\", header: \"answer.h\", sources: [\"answer.c\"] }",
    );
    // In a namespace of its own, `demo::`, whatever else is called the same.
    std::fs::write(app.join("main.som"), "use demo\n\nfn demo_answer() -> i32 = 0\n\nfn main() -> i32 = demo::demo_answer()\n").unwrap();
    let out = run_with_cache(&dir, &app, &["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
    // As `as` renames a package: `use demo as d`.
    std::fs::write(app.join("main.som"), "use demo as d\n\nfn main() -> i32 = d::demo_answer()\n").unwrap();
    let out = run_with_cache(&dir, &app, &["run", "."]);
    assert_eq!(out.status.code(), Some(42), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_profiled_shader_counts_the_ways_of_an_if_by_a_uniform_with_much_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let program = r#"use som::gpu

@Copy
struct Asked { rough: bool, tiny: bool, split: bool }

fn bumps(x: f32) -> f32 {
    let mut sum = x
    for k in 0..200 { sum += (x * k as f32).sin() }
    sum
}

fn of(i: usize, asked: &Asked) -> f32 {
    let mut x = i as f32
    if !asked.rough { x += 1.0 } else { x += bumps(x) }
    if asked.tiny { x += 3.0 }
    @variant if asked.split { x += bumps(x) }
    if x > 4.0 { x += bumps(x) }
    x
}

fn main() {
    let asked = Asked { rough: false, tiny: false, split: false }
    let _wgsl = gpu::compute((i: usize) => of(i, &asked))
}
"#;
    std::fs::write(dir.path().join("main.som"), program).unwrap();
    let wgsl = |args: &[&str]| {
        let mut all = vec!["build", "main.som", "--emit", "wgsl=-"];
        all.extend(args);
        let out = som(dir.path(), &all);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        stdout(&out)
    };
    let profiled = wgsl(&["--profile"]);
    let ways: Vec<&str> = (profiled.lines())
        .filter(|l| l.starts_with("// count: much") || l.starts_with("// count: little"))
        .collect();
    assert_eq!(ways.len(), 2, "{ways:?}");
    // The way without comes first, as the `if` is on the opposite.
    assert!(ways[0].starts_with("// count: little asked.rough 0 1 "), "{ways:?}");
    assert!(ways[1].starts_with("// count: much asked.rough 0 1 "), "{ways:?}");
    assert!(ways[0].ends_with(" of main.som:14"), "{ways:?}");
    assert!(!profiled.contains("//?"), "{profiled}");
    assert!(!wgsl(&[]).contains("asked.rough 0 1"));
}

#[test]
fn a_draft_says_what_it_leaves_and_strict_proves_it() {
    let dir = tempfile::tempdir().unwrap();
    let source = "@draft\nfn pick(xs: [i32; 3], i: usize) -> i32 {\n    let mut sum = 0\n    for k in 0..i { sum += xs[k] }\n    \
                  sum / xs[i]\n}\n\nfn main() -> i32 = pick([1, 2, 3], 1)\n";
    std::fs::write(dir.path().join("main.som"), source).unwrap();
    let said = |args: &[&str]| {
        let out = som(dir.path(), args);
        let text = stdout(&out) + &String::from_utf8_lossy(&out.stderr);
        (out.status.success(), text)
    };
    let left = "3 checks left to run time in 1 `@draft` function";
    let (ok, text) = said(&["check", "main.som"]);
    assert!(ok && text.contains(left), "{text}");
    let (ok, text) = said(&["build", "main.som"]);
    assert!(ok && text.contains(left), "{text}");
    // One error for each check counted.
    let (ok, text) = said(&["check", "--strict", "main.som"]);
    assert!(!ok && text.contains("due to 3 errors"), "{text}");
    // Though it's built already, without.
    for command in ["build", "run", "test"] {
        let (ok, text) = said(&[command, "--strict", "main.som"]);
        assert!(!ok && text.contains("due to 3 errors"), "{command}: {text}");
    }
}

#[test]
fn a_package_file_read_with_a_std_that_does_not_check_shows_its_errors() {
    let dir = project();
    std::fs::write(dir.path().join("@package.som"), "Package { name: \"x\" }\n").unwrap();
    let std = dir.path().join("std");
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../std");
    let mut folders = vec![(from, std.clone())];
    while let Some((from, to)) = folders.pop() {
        std::fs::create_dir_all(&to).unwrap();
        for entry in std::fs::read_dir(from).unwrap().flatten() {
            let to = to.join(entry.file_name());
            if entry.path().is_file() {
                std::fs::copy(entry.path(), to).unwrap();
            } else if entry.file_name() != ".build" {
                folders.push((entry.path(), to));
            }
        }
    }
    let math = std.join("math.som");
    let text = std::fs::read_to_string(&math).unwrap() + "\nfn broken() -> i32 { \"no\" }\n";
    std::fs::write(&math, text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_som"))
        .current_dir(dir.path())
        .env("SOM_STD", &std)
        .args(["check", "."])
        .output()
        .expect("som runs");
    let said = String::from_utf8_lossy(&output.stderr).into_owned() + &stdout(&output);
    assert!(said.contains("due to 1 error"), "{said}");
    assert!(said.contains("math.som"), "{said}");
}

#[test]
fn a_name_an_imported_module_lacks_is_not_told_to_import_it() {
    let dir = project();
    std::fs::write(dir.path().join("main.som"), "use som::c\nfn main() -> i32 { c::nofn_at_all(1) }\n").unwrap();
    let output = som(dir.path(), &["check", "main.som"]);
    let said = String::from_utf8_lossy(&output.stderr).into_owned() + &stdout(&output);
    assert!(said.contains("`som::c` has no `nofn_at_all`"), "{said}");
    assert!(!said.contains("isn't imported"), "{said}");
}

#[test]
fn a_c_function_named_without_its_library_is_written_with_it() {
    let dir = project();
    let program = "extern \"c\" { fn dlsym(handle: *, name: cstr) -> * }\nfn main() { dlsym(\"x\", \"y\") }\n";
    std::fs::write(dir.path().join("main.som"), program).unwrap();
    let output = som(dir.path(), &["check", "main.som"]);
    let said = String::from_utf8_lossy(&output.stderr).into_owned() + &stdout(&output);
    assert!(said.contains("change to `c::dlsym`"), "{said}");
    assert!(!said.contains("extern::c"), "{said}");
}

#[test]
fn a_condition_on_self_is_written_as_self_s_field() {
    let dir = project();
    let program = "struct Slots { items: List<u64> }\nimpl Slots {\n    prop count = .items.len\n    @require i < .count\n    fn read(&self, i: usize) -> u64 = .items[i]\n    fn first(&self, i: usize) -> u64 = .read(i)\n}\nfn main() {}\n";
    std::fs::write(dir.path().join("main.som"), program).unwrap();
    let output = som(dir.path(), &["check", "main.som"]);
    let said = String::from_utf8_lossy(&output.stderr).into_owned() + &stdout(&output);
    assert!(said.contains("can't tell `i < .count` holds here"), "{said}");
    assert!(said.contains("check it first: `if i < .count { … }`"), "{said}");
}

/// What's imported from its header is written to a folder of its own, which names the script too.
#[test]
fn a_script_with_a_header_is_found_from_the_programs_own_folder() {
    let dir = tempfile::tempdir().unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
    write("page.h", "int page_width(void);\n");
    write("page.js", "export const page_width = () => 7;\n");
    write(
        "main.som",
        "use extern \"page.js\" from \"page.h\"\nfn main() -> i32 = page::page_width()\n",
    );
    let out = som(dir.path(), &["check", "--target", "web", "."]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
