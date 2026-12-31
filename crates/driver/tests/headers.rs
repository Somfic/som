//! `extern "lib" from "lib.h"` imports, and hand-written declarations checked against
//! the header, with a small library compiled by the system C compiler.

use som_driver::{Error, Failed, LibraryError, LibraryWarning, LoadError, Options, Warning, check};
use std::path::Path;
use std::process::Command;

const HEADER: &str = "
// A pair of numbers
typedef struct Pair {
    int left;    // The left one
    float right; // The right one
} Pair;
typedef struct Buffer { int data[4]; } Buffer;
int demo_add(int a, int b);
Pair demo_pair(int left);
int demo_count(const char *format, ...);
int demo_sum(Buffer buffer);
void demo_long(long double x);
// Section heading, not documentation
int AddNumbers(int a, int b); // Adds two numbers
/** Frames per second. */
int GetFPS(void);
#define DEMO_API extern
typedef struct demo_size { int w; int h; int sampleRate; } demo_size;
/*
Makes a size.

    demo_size s = demo_size_of(2);
*/
DEMO_API demo_size demo_size_of(int w);
/* Frees nothing,    */
/* in two lines.     */
DEMO_API void demo_free(void);
int demo_left(Pair pair);
void demo_widen(demo_size *size);
typedef struct demo_db demo_db;
int demo_open(int answer, demo_db **db);
int demo_query(const demo_db *db);
// Keys
typedef enum {
    DEMO_KEY_NULL = 0,  // No key
    DEMO_KEY_A = 65,
    DEMO_KEY_B,
    DEMO_KEY_LEFT_ARROW = 263,
} DemoKey;
int demo_key(int key);
#define DEMO_MAX 40
#define DEMO_PI 3.5f
#define DEMO_HALF_PI (DEMO_PI / 2.0f)
#define DEMO_MASK (~0u >> 28)
#define DEMO_NAME \"demo\"
#define DEMO_CLEAR \"\\033[2J\\x1b[H{}\\n\"
#define DEMO_ICON \"\\xee\\x85\\xb8\"
#define DEMO_BYTES \"\\xff\\xfe\"
#define DEMO_PAIR (Pair){ 2, 0.25f } // Two and a quarter
#define DEMO_SQUARE(x) ((x) * (x))
#define DEMO_CALL demo_add(1, 2)
";

const SOURCE: &str = "
#include <stdarg.h>
#include \"demo.h\"
int demo_add(int a, int b) { return a + b; }
Pair demo_pair(int left) { Pair p = { left, 1.5f }; return p; }
int demo_count(const char *format, ...) { return 3; }
void demo_long(long double x) {}
int demo_sum(Buffer buffer) { return buffer.data[0]; }
int AddNumbers(int a, int b) { return a + b; }
int GetFPS(void) { return 60; }
demo_size demo_size_of(int w) { demo_size s = { w, w, 2 * w }; return s; }
void demo_free(void) {}
int demo_left(Pair pair) { return pair.left; }
void demo_widen(demo_size *size) { size->w += 1; }
struct demo_db { int answer; };
static struct demo_db the_db;
int demo_open(int answer, demo_db **db) { the_db.answer = answer; *db = &the_db; return 0; }
int demo_query(const demo_db *db) { return db->answer; }
int demo_key(int key) { return key; }
";

/// A directory with `demo.h` and the shared library `demo` built from it.
fn project() -> tempfile::TempDir {
    project_in(&std::env::temp_dir())
}

/// As `project`, in a directory of its own in `parent`.
fn project_in(parent: &Path) -> tempfile::TempDir {
    let dir = tempfile::tempdir_in(parent).unwrap();
    std::fs::write(dir.path().join("demo.h"), HEADER).unwrap();
    std::fs::write(dir.path().join("demo.c"), SOURCE).unwrap();
    let library = if cfg!(target_os = "macos") {
        "libdemo.dylib"
    } else {
        "libdemo.so"
    };
    let status = Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(dir.path().join(library))
        .arg(dir.path().join("demo.c"))
        .status()
        .unwrap();
    assert!(status.success());
    dir
}

fn write(dir: &Path, source: &str) -> std::path::PathBuf {
    let path = dir.join("main.som");
    std::fs::write(&path, source).unwrap();
    path
}

fn kinds(result: Result<som_driver::Checked, Failed>) -> Vec<String> {
    result
        .err()
        .map(|f| f.errors)
        .unwrap_or_default()
        .iter()
        .map(Error::kind)
        .collect()
}

/// The warnings a program that passes its checks gets, as `kind name…`.
fn warnings(main: &Path) -> Vec<String> {
    let checked = check(main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    (checked.warnings.iter())
        // What only an editor shows, faded, isn't what these are about.
        .filter(|w| !w.is_needless())
        // Nor what could be written shorter.
        .filter(|w| !matches!(w, Warning::Shorter(_)))
        .map(|w| match w {
            Warning::Library(LibraryWarning::DeclaredInHeader { functions, all, .. }) => {
                let names: Vec<&str> = functions.iter().map(|f| f.name.as_str()).collect();
                format!(
                    "{} {}{}",
                    w.kind(),
                    names.join(" "),
                    if *all { " (all)" } else { "" }
                )
            }
            Warning::Library(LibraryWarning::StructInHeader { name, imported, .. }) => {
                format!("{} {name} as {imported}", w.kind())
            }
            Warning::CouldBeConst(_)
            | Warning::Reported(_)
            | Warning::Unavailable(_)
            | Warning::CantRun(_)
            | Warning::NeedlessCast(_)
            | Warning::NeedlessFrom { .. }
            | Warning::SettledCondition(_)
            | Warning::Proven(_)
            | Warning::NeedlessParens(_)
            | Warning::NeedlessSemicolon(_)
            | Warning::NeedlessComma(_)
            | Warning::NeedlessQualifier(_)
            | Warning::NeedlessModule(_)
            | Warning::CouldBeSelf(_)
            | Warning::NeedlessImplParams(_)
            | Warning::Unused(_)
            | Warning::Suspicious(_)
            | Warning::Signature(_)
            | Warning::Shorter(_)
            | Warning::Drafted(_) => w.kind(),
        })
        .collect()
}

#[test]
fn imported_functions_and_structs_can_be_used() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" from \"demo.h\";
         fn main() -> i32 {
             let p: demo::Pair = demo::demo_pair(40);
             demo::demo_add(p.left, 2) + demo::demo_count(\"%d %d\", 1, 2) - 3
         }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );
}

#[test]
fn imported_structs_are_copied_and_pointer_parameters_take_references() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" from \"demo.h\";
         fn main() -> i32 {
             let p = demo::demo_pair(20);
             let mut s = demo::demo_size_of(1);
             demo::demo_widen(&mut s);
             demo::demo_left(p) + demo::demo_left(p) + s.w
         }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );
}

#[test]
fn structs_the_header_only_declares_are_handles() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" from \"demo.h\";
         fn main() -> i32 {
             demo::demo_open(42, out db);
             let copy = db;
             demo::demo_query(db) + demo::demo_query(copy) - 42
         }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let generated = std::fs::read_to_string(dir.path().join(".build/imports/demo.som")).unwrap();
    assert!(generated.contains("extern struct DemoDb;"), "{generated}");
    assert!(
        generated.contains("fn demo_open(answer: i32, db: &mut DemoDb) -> i32;"),
        "{generated}"
    );
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );

    // Only C can make one.
    let main = write(
        dir.path(),
        "extern \"demo\" from \"demo.h\";
         fn main() { let db = demo::DemoDb {}; }",
    );
    assert_eq!(
        kinds(check(&main, &Options::default())),
        ["ConstructHandle"]
    );
}

#[test]
fn array_fields_are_arrays() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" from \"demo.h\"
fn main() -> i32 { demo::demo_sum(demo::Buffer { data: [1, 2, 3, 4] }) }",
    );
    assert_eq!(kinds(check(&main, &Options::default())), [""; 0]);
}

#[test]
fn functions_som_cannot_express_are_left_out() {
    // som has no `long double`, so `demo_long` isn't imported.
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" from \"demo.h\"; fn main() { demo::demo_long(0) }",
    );
    assert_eq!(
        kinds(check(&main, &Options::default())),
        ["UnknownFunction"]
    );
}

#[test]
fn a_union_is_its_member_laid_out_as_it_and_other_layouts_are_left_out() {
    // A function taking a struct som can't lay out as C does, by value, isn't imported.
    let dir = project();
    let mut header = std::fs::read_to_string(dir.path().join("demo.h")).unwrap();
    header.push_str(
        "typedef struct Address { union { int word; char byte; } parts; } Address;
typedef struct Choice { int kind; union { int a; float b; }; } Choice;
typedef struct Flags { unsigned on : 1; unsigned rest : 31; } Flags;
typedef struct Mixed { union { char text[5]; int word; } parts; } Mixed;
#define word_ parts.word
#pragma pack(4)
typedef struct Packed { int a; long long b; } Packed;
#pragma pack()
int demo_mixed(Mixed mixed);
int demo_packed(Packed packed);
int demo_address(Address address);
int demo_choice(Choice choice);
int demo_flags(Flags flags);
",
    );
    std::fs::write(dir.path().join("demo.h"), header).unwrap();
    let mut source = std::fs::read_to_string(dir.path().join("demo.c")).unwrap();
    source.push_str(
        "int demo_address(Address address) { return address.parts.word; }
int demo_choice(Choice choice) { return choice.a; }
int demo_flags(Flags flags) { return flags.on; }
int demo_mixed(Mixed mixed) { return mixed.parts.word; }
int demo_packed(Packed packed) { return packed.a; }
",
    );
    std::fs::write(dir.path().join("demo.c"), source).unwrap();
    let library = match cfg!(target_os = "macos") {
        true => "libdemo.dylib",
        false => "libdemo.so",
    };
    let built = Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(dir.path().join(library))
        .arg(dir.path().join("demo.c"))
        .status()
        .unwrap();
    assert!(built.success());
    for (call, expected) in [
        // By the name the header has for the member, `#define word_ parts.word`.
        ("demo_address(demo::Address { word_: 1 })", vec![]),
        // Not `b`: C passes what can be an `int` or a `float` as an `int`.
        ("demo_choice(demo::Choice { kind: 1, a: 2 })", vec![]),
        ("demo_mixed(0)", vec!["UnknownFunction"]),
        ("demo_packed(0)", vec!["UnknownFunction"]),
        ("demo_flags(0)", vec!["UnknownFunction"]),
        ("demo_add(1, 2)", vec![]),
    ] {
        let main = write(
            dir.path(),
            &format!("extern \"demo\" from \"demo.h\"; fn main() -> i32 {{ demo::{call} }}"),
        );
        assert_eq!(kinds(check(&main, &Options::default())), expected, "{call}");
    }
}

#[test]
fn a_missing_header_is_reported() {
    let dir = project();
    let main = write(dir.path(), "extern \"demo\" from \"nope.h\"; fn main() {}");
    match check(&main, &Options::default())
        .err()
        .unwrap()
        .errors
        .as_slice()
    {
        [Error::Load(LoadError::HeaderNotFound { header, .. })] => assert_eq!(header, "nope.h"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn hand_written_declarations_are_checked_against_the_header() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" {
             fn demo_add(a: i32, b: f32) -> i32;
             fn demo_pair() -> Pair;
             fn demo_count(format: &str) -> i32;
         }
         struct Pair { left: i32, right: f32 }
         fn main() {}",
    );
    let problems: Vec<String> = check(&main, &Options::default())
        .err()
        .unwrap()
        .errors
        .into_iter()
        .map(|e| match e {
            Error::Library(LibraryError::HeaderMismatch {
                function, problem, ..
            }) => format!("{function}: {}", problem.plain()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        problems,
        [
            "demo_add: parameter `b` is `i32` there, not `f32`",
            "demo_pair: takes 1 parameter there, not 0",
            "demo_count: takes extra arguments (`...`) there",
        ]
    );
}

#[test]
fn matching_declarations_pass_and_any_pointer_is_fine() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" { fn demo_add(x: i32, y: i32) -> i32; fn demo_count(format: *, ...) -> i32; }
         fn main() -> i32 { demo::demo_add(1, 2) }",
    );
    assert!(check(&main, &Options::default()).is_ok());
}

#[test]
fn a_bare_extern_imports_the_library_header() {
    let dir = project();
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { demo::demo_add(40, 2) }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );

    let main = write(dir.path(), "extern \"nothing_here\"; fn main() {}");
    assert_eq!(kinds(check(&main, &Options::default())), ["HeaderNotFound"]);
}

#[test]
fn a_header_can_include_others_from_where_it_was_found() {
    // Homebrew's gc: `include/gc.h` is `#include <gc/gc.h>`, where the declarations are.
    let dir = project();
    std::fs::create_dir(dir.path().join("demo")).unwrap();
    std::fs::rename(dir.path().join("demo.h"), dir.path().join("demo/demo.h")).unwrap();
    std::fs::write(dir.path().join("demo.h"), "#include <demo/demo.h>\n").unwrap();
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { demo::demo_add(40, 2) }",
    );
    check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let text = std::fs::read_to_string(dir.path().join(".build").join("imports").join("demo.som"))
        .unwrap();
    assert!(
        text.contains(
            "    /// Frees nothing,\n    /// in two lines.\n    @c_type(\"void (void)\")\n    pub fn demo_free();"
        ),
        "documentation comes from the included header:\n{text}"
    );
}

#[test]
fn a_macro_making_a_struct_is_its_constant_from_a_relative_path() {
    // Made through a macro that takes arguments, as `webgpu.h`'s are: clang works it out.
    // Below the current directory, as a path with enough `..` is found from anywhere.
    let here = std::env::current_dir().unwrap();
    let dir = project_in(&here);
    let header = format!(
        "{HEADER}\n#define MAKE(type, value) ((type) value)\n#define COMMA ,\n\
         #define PAIR_INIT MAKE(Pair, {{ 40 COMMA 2.0f }})\n"
    );
    std::fs::write(dir.path().join("demo.h"), header).unwrap();
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { Pair::INIT.left }",
    );
    let relative = main.strip_prefix(&here).unwrap();
    check(relative, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn a_bare_extern_finds_a_header_in_a_folder_named_after_it() {
    // Homebrew's miniaudio: `include/miniaudio/miniaudio.h`.
    let dir = project();
    std::fs::create_dir(dir.path().join("demo")).unwrap();
    std::fs::rename(dir.path().join("demo.h"), dir.path().join("demo/demo.h")).unwrap();
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { demo::demo_add(40, 2) }",
    );
    check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
}

#[test]
fn a_struct_with_the_same_layout_stands_in_for_the_headers() {
    let dir = project();
    let same = "struct Two { a: i32, b: f32 } use extern \"demo\" { fn demo_pair(left: i32) -> Two; } fn main() {}";
    assert!(check(&write(dir.path(), same), &Options::default()).is_ok());

    let different = "struct Two { a: i32, b: i32 } use extern \"demo\" { fn demo_pair(left: i32) -> Two; } fn main() {}";
    assert_eq!(
        kinds(check(&write(dir.path(), different), &Options::default())),
        ["HeaderMismatch"]
    );
}

#[test]
fn hand_written_declarations_go_in_the_library_module() {
    let dir = project();
    let qualified = "extern \"demo\" { fn demo_add(a: i32, b: i32) -> i32; } fn main() -> i32 { demo::demo_add(1, 2) }";
    assert!(check(&write(dir.path(), qualified), &Options::default()).is_ok());

    let bare = "extern \"demo\" { fn demo_add(a: i32, b: i32) -> i32; } fn main() -> i32 { demo_add(1, 2) }";
    assert_eq!(
        kinds(check(&write(dir.path(), bare), &Options::default())),
        ["UnknownFunction"]
    );
}

#[test]
fn imported_names_are_snake_case_and_link_to_the_c_names() {
    let dir = project();
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { demo::add_numbers(demo::get_fps(), 2) - 20 }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );
}

#[test]
fn hand_written_snake_case_names_link_to_the_c_names() {
    let dir = project();
    let main = write(
        dir.path(),
        "use extern \"demo\" { fn add_numbers(a: i32, b: i32) -> i32; } fn main() -> i32 { demo::add_numbers(40, 2) }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );

    // Checked against the header by the name it links to.
    let wrong = write(
        dir.path(),
        "use extern \"demo\" { fn add_numbers(a: i32) -> i32; } fn main() {}",
    );
    assert_eq!(
        kinds(check(&wrong, &Options::default())),
        ["HeaderMismatch"]
    );
}

#[test]
fn imports_are_cached_in_a_readable_file_and_refreshed_when_the_header_changes() {
    let dir = project();
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { demo::add_numbers(40, 2) }",
    );
    check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));

    let cache = dir.path().join(".build").join("imports").join("demo.som");
    let text = std::fs::read_to_string(&cache).unwrap();
    assert!(
        text.contains("fn add_numbers(a: i32, b: i32) -> i32;"),
        "{text}"
    );

    // Reused as long as nothing changed: a mark added to it survives.
    std::fs::write(&cache, format!("{text}// still here\n")).unwrap();
    check(&main, &Options::default()).unwrap();
    assert!(
        std::fs::read_to_string(&cache)
            .unwrap()
            .ends_with("// still here\n")
    );

    // A changed header regenerates it.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    std::fs::write(
        dir.path().join("demo.h"),
        format!("{HEADER}int demo_new(void);\n"),
    )
    .unwrap();
    check(&main, &Options::default()).unwrap();
    assert!(
        !std::fs::read_to_string(&cache)
            .unwrap()
            .contains("// still here")
    );
}

#[test]
fn imported_structs_are_pascal_case_with_snake_case_fields() {
    let dir = project();
    let main = write(
        dir.path(),
        "use extern \"demo\";
         fn main() -> i32 {
             let s: DemoSize = demo::demo_size_of(10);
             s.w + s.h + s.sample_rate + 2
         }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );
}

#[test]
fn header_comments_become_doc_comments() {
    let dir = project();
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { demo::get_fps() }",
    );
    check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let text = std::fs::read_to_string(dir.path().join(".build").join("imports").join("demo.som"))
        .unwrap();

    for expected in [
        "/// A pair of numbers\npub struct Pair {\n    /// The left one\n    pub left: i32,\n    /// The right one\n    pub right: f32,",
        // Each function's own C type, between its documentation and itself.
        "    /// Adds two numbers\n    @c_type(\"int (int, int)\")\n    pub fn add_numbers(",
        "    /// Frames per second.\n    @c_type(\"int (void)\")\n    pub fn get_fps(",
        // A `/* */` block above a macro-prefixed declaration, kept as Markdown.
        "    /// Makes a size.\n    ///\n    ///     demo_size s = demo_size_of(2);\n    pub fn demo_size_of(w: i32) -> DemoSize;",
        "    /// Frees nothing,\n    /// in two lines.\n    @c_type(\"void (void)\")\n    pub fn demo_free();",
    ] {
        assert!(text.contains(expected), "missing:\n{expected}\nin:\n{text}");
    }
    assert!(
        !text.contains("Section heading"),
        "a section heading isn't documentation:\n{text}"
    );
}

#[test]
fn checking_a_generated_file_checks_its_program() {
    let dir = project();
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { demo::demo_add(40, 2) }",
    );
    check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let generated = dir.path().join(".build").join("imports").join("demo.som");

    // Opening it in an editor checks it; that mustn't import the header again, into
    // `.build/imports/.build/`.
    let imports = dir.path().join(".build").join("imports");
    check(&generated, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    check(&imports, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    assert!(!imports.join(".build").exists());
}

#[test]
fn importable_lists_libraries_with_headers_and_bundled_modules() {
    let dir = project();
    let found = som_driver::importable(dir.path(), &Options::default());
    assert!(
        found
            .libraries
            .iter()
            .any(|(l, path)| l == "demo" && path.is_file()),
        "{found:?}"
    );
    assert!(found.modules.contains(&"som".to_string()));

    // Without its header, a library can't be imported with `extern "demo";`.
    std::fs::remove_file(dir.path().join("demo.h")).unwrap();
    let found = som_driver::importable(dir.path(), &Options::default());
    assert!(
        !found.libraries.iter().any(|(l, _)| l == "demo"),
        "{found:?}"
    );
}

#[test]
fn origins_say_where_functions_and_structs_are_declared() {
    // `demo.h` is a wrapper; the declarations are in `demo/demo.h`, as with Homebrew's gc.
    let dir = project();
    std::fs::create_dir(dir.path().join("demo")).unwrap();
    std::fs::rename(dir.path().join("demo.h"), dir.path().join("demo/demo.h")).unwrap();
    std::fs::write(dir.path().join("demo.h"), "#include <demo/demo.h>\n").unwrap();
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { demo::demo_add(40, 2) }",
    );
    check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));

    let origins = som_driver::origins(&dir.path().join(".build").join("imports").join("demo.som"));
    let header = std::fs::read_to_string(dir.path().join("demo/demo.h")).unwrap();
    let line_of = |text: &str| header.lines().position(|l| l.contains(text)).unwrap() + 1;
    for (name, declared) in [
        ("demo_add", "int demo_add("),
        ("get_fps", "int GetFPS("),
        ("Pair", "typedef struct Pair"),
    ] {
        let (file, line) = &origins[name];
        assert!(file.ends_with("demo/demo.h"), "{name}: {file:?}");
        assert_eq!(*line, line_of(declared), "{name}");
    }
}

#[test]
fn unsaved_text_is_analyzed_instead_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let main = write(dir.path(), "fn main() -> i32 { 1 }");
    let options = Options {
        overlay: [(main.clone(), "fn main() -> i32 { missing() }".to_string())].into(),
        ..Options::default()
    };
    assert_eq!(
        som_driver::analyze(&main, &options)
            .errors
            .iter()
            .map(Error::kind)
            .collect::<Vec<_>>(),
        ["UnknownFunction"]
    );
    assert!(
        som_driver::analyze(&main, &Options::default())
            .errors
            .is_empty()
    );
}

#[test]
fn enums_become_enums_whose_variants_convert_to_their_numbers() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" from \"demo.h\";
         fn main() -> i32 {
             // `DEMO_KEY_B` follows `DEMO_KEY_A = 65`, so it's 66.
             let b = demo::demo_key(demo::DemoKey::B as i32);
             b - 24 + demo::DemoKey::LeftArrow as i32 - 263 + demo::DemoKey::Null as i32
         }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );
}

#[test]
fn defines_that_stand_for_values_become_constants() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" from \"demo.h\";
         fn main() -> i32 {
             let p = demo::Pair::DEMO_PAIR;
             let half = (demo::DEMO_HALF_PI * 4.0) as i32;
             // 40 + 2 + 7 - 15 + 8
             demo::DEMO_MAX + demo_left(p) + half - demo::DEMO_MASK as i32 + (p.right * 32.0) as i32
         }
         fn demo_left(p: demo::Pair) -> i32 = demo::demo_left(p);",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let generated = std::fs::read_to_string(dir.path().join(".build/imports/demo.som")).unwrap();
    for expected in [
        "pub @const DEMO_MAX: i32 = 40;",
        "pub @const DEMO_PI: f32 = 3.5;",
        "pub @const DEMO_HALF_PI: f32 = 1.75;",
        "pub @const DEMO_MASK: u32 = 15;",
        "pub @const DEMO_NAME: cstr = \"demo\";",
        "pub @const DEMO_CLEAR: cstr = \"\\x1b[2J\\x1b[H{{}}\\n\";",
        // A character written out in UTF-8, as an icon font's names are.
        "pub @const DEMO_ICON: cstr = \"\u{e178}\";",
        "impl Pair {\n    /// Two and a quarter\n    pub @const DEMO_PAIR = Pair { left: 2, right: 0.25 };\n}",
    ] {
        assert!(
            generated.contains(expected),
            "{expected:?} in:\n{generated}"
        );
    }
    // Macros taking arguments, and calls, aren't values.
    assert!(!generated.contains("DEMO_SQUARE") && !generated.contains("DEMO_CALL"));
    // Bytes that aren't text are left out.
    assert!(!generated.contains("DEMO_BYTES"));
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );
}

#[test]
fn declarations_the_header_already_has_are_warned_about() {
    let dir = project();
    let main = write(
        dir.path(),
        "struct Pair { left: i32, right: f32 }
         extern \"demo\" {
             fn demo_add(a: i32, b: i32) -> i32;
             fn demo_pair(left: i32) -> Pair;
             fn AddNumbers(x: i32, y: i32) -> i32;
         }
         fn main() -> i32 { demo::demo_add(1, 2) }",
    );
    assert_eq!(
        warnings(&main),
        [
            "StructInHeader Pair as demo::Pair",
            "DeclaredInHeader demo_add demo_pair AddNumbers (all)",
        ]
    );
    let block = (check(&main, &Options::default())
        .unwrap()
        .warnings
        .into_iter())
    .filter(|w| !w.is_needless() && !matches!(w, Warning::Shorter(_)))
    .last()
    .unwrap();
    assert!(
        (block.to_diagnostic().reasons.iter()).any(|h| h.plain()
            == "imported, they're named in snake_case: `AddNumbers` is `demo::add_numbers`"),
        "{block:?}"
    );
}

#[test]
fn only_the_declarations_the_header_already_has_are_pointed_out() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern \"demo\" { fn demo_add(x: i32, y: i32) -> i32; fn demo_count(format: *, ...) -> i32; }
         fn main() -> i32 { demo::demo_add(1, 2) }",
    );
    assert_eq!(warnings(&main), ["DeclaredInHeader demo_add"]);
}

#[test]
fn declarations_that_say_more_than_the_header_are_not_warned_about() {
    let dir = project();
    // A pointer where the header has `cstr`, a struct of another name, a reference for a pointer.
    let main = write(
        dir.path(),
        "struct Two { a: i32, b: f32 }
         struct Size { w: i32, h: i32, rate: i32 }
         extern \"demo\" {
             fn demo_count(format: *, ...) -> i32;
             fn demo_pair(left: i32) -> Two;
             fn demo_widen(size: &mut Size);
         }
         fn main() {}",
    );
    assert_eq!(warnings(&main), Vec::<String>::new());
}

/// `source` with every edit of the first fix of each warning made, as an editor would.
fn fixed(main: &Path) -> String {
    let checked = check(main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let mut edits: Vec<(std::ops::Range<usize>, String)> = (checked.warnings.iter())
        .filter(|w| !w.is_needless())
        // Nor what could be written shorter.
        .filter(|w| !matches!(w, Warning::Shorter(_)))
        .flat_map(|w| w.to_diagnostic().fixes.into_iter().take(1))
        .flat_map(|fix| fix.edits)
        .map(|(span, text)| (span.start_offset..span.start_offset + span.length, text))
        .collect();
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut source = std::fs::read_to_string(main).unwrap();
    for (range, text) in edits {
        source.replace_range(range, &text);
    }
    source
}

#[test]
fn the_fix_replaces_the_block_with_the_import_and_removes_the_structs() {
    let dir = project();
    let main = write(
        dir.path(),
        "/// Two numbers.
pub struct Pair { left: i32, right: f32 }
use extern \"demo\" {
    fn demo_add(a: i32, b: i32) -> i32;
    fn demo_pair(left: i32) -> Pair;
}
fn main() {}
",
    );
    assert_eq!(fixed(&main), "use extern \"demo\";\nfn main() {}\n");
}

#[test]
fn the_fix_keeps_the_declarations_that_differ() {
    let dir = project();
    let main = write(
        dir.path(),
        "fn main() {}
    extern \"demo\" {
        fn demo_add(a: i32, b: i32) -> i32;
        fn demo_count(format: *, ...) -> i32;
    }
",
    );
    assert_eq!(
        fixed(&main),
        "fn main() {}
    extern \"demo\";
    extern \"demo\" {
        fn demo_count(format: *, ...) -> i32;
    }
"
    );
}

#[test]
fn a_header_in_its_own_folder_brings_in_the_constants_of_the_folder() {
    // `include/demo/demo.h` includes `demo_more.h`, as CUI's `cui.h` does `cui_icons.h`: `extern "demo";` finds the first as
    // `demo/demo.h`, and the constants of the second are as much the library's.
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("demo")).unwrap();
    std::fs::write(
        dir.path().join("demo/demo.h"),
        "#include \"demo_more.h\"\n#define DEMO_OWN 5\nint demo_zero(void);\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("demo/demo_more.h"),
        "#define DEMO_MORE 37\n#define DEMO_ICON \"\\xee\\x85\\xb8\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("demo.c"),
        "int demo_zero(void) { return 0; }",
    )
    .unwrap();
    let library = if cfg!(target_os = "macos") {
        "libdemo.dylib"
    } else {
        "libdemo.so"
    };
    let status = Command::new("cc")
        .args(["-shared", "-fPIC", "-o"])
        .arg(dir.path().join(library))
        .arg(dir.path().join("demo.c"))
        .status()
        .unwrap();
    assert!(status.success());
    let main = write(
        dir.path(),
        "use extern \"demo\"; fn main() -> i32 { demo::demo_zero() + demo::DEMO_OWN + demo::DEMO_MORE }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let generated = std::fs::read_to_string(dir.path().join(".build/imports/demo.som")).unwrap();
    for expected in [
        "pub @const DEMO_OWN: i32 = 5;",
        "pub @const DEMO_MORE: i32 = 37;",
        "pub @const DEMO_ICON: cstr = \"\u{e178}\";",
    ] {
        assert!(
            generated.contains(expected),
            "{expected:?} in:\n{generated}"
        );
    }
    let exe =
        som_driver::build(&checked, &dir.path().join("program"), &Default::default()).unwrap();
    assert_eq!(
        som_driver::run(&checked, &exe, &[]).unwrap().code(),
        Some(42)
    );
}

#[test]
fn a_plain_extern_of_the_c_library_is_declared_to_c_as_it_is_there() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern { fn puts(s: cstr); fn malloc(size: i32) -> * } fn main() { puts(\"x\"); let _ = malloc(4) }",
    );
    let checked = check(&main, &Options::default()).unwrap_or_else(|e| panic!("{e:?}"));
    let types: Vec<(String, Option<String>)> = (checked.mir.funcs.iter())
        .filter_map(|f| Some((f.link_name.clone()?, f.c_type.clone())))
        .filter(|(name, _)| name == "puts" || name == "malloc")
        .collect();
    assert_eq!(types.len(), 2, "{types:?}");
    for (name, c_type) in types {
        let c_type = c_type.unwrap_or_else(|| panic!("`{name}` has no type of C's"));
        assert!(!c_type.starts_with("void ("), "{name}: {c_type}");
    }
}

#[test]
fn a_plain_extern_c_cannot_convert_is_an_error() {
    let dir = project();
    let main = write(
        dir.path(),
        "extern { fn free(p: *) -> i32; fn malloc(size: *) -> *; fn abs(n: i32) -> cstr } fn main() {}",
    );
    let found = kinds(check(&main, &Options::default()));
    assert_eq!(found, ["HeaderMismatch", "HeaderMismatch", "HeaderMismatch"]);
}
