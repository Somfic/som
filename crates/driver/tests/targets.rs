//! What's worked out while compiling follows the system compiled for: a pointer and a
//! `usize` are 4 bytes on WebAssembly, 8 on the compiler's own (64-bit) system.

use som_driver::toolchain::{Target, Toolchain, Triple};
use som_driver::{Options, Warning, analyze, check, program_root};

fn options(triple: Option<Triple>) -> Options {
    Options {
        toolchain: Toolchain {
            target: Target::new(triple, None),
            ..Toolchain::default()
        },
        ..Options::default()
    }
}

/// The errors checking `source` for `triple` finds, as text.
fn errors(source: &str, triple: Option<Triple>) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.som");
    std::fs::write(&path, source).unwrap();
    match check(&path, &options(triple)) {
        Ok(_) => Vec::new(),
        Err(failed) => (failed.errors.iter()).map(|e| format!("{e:?}")).collect(),
    }
}

const SIZES: &str = "
use som::mem;

struct Pair { a: *, n: usize }

@const POINTER: usize = mem::size_of<*>();
@assert(mem::size_of<Pair>() == 2 * POINTER, \"a pointer and a usize\");
@assert(mem::size_of<&[u8]>() == 2 * POINTER, \"where a slice starts, and its length\");
@assert(usize::MAX / 2 + 1 > 0, \"usize::MAX\");
@assert((usize::MAX / 2 + 1) *% 2 == 0, \"usize wraps at its width\");
@assert(\"{POINTER}\".len == 1, \"a constant string\");

fn main() -> i32 = POINTER as i32;
";

#[test]
fn sizes_are_the_targets() {
    assert_eq!(
        errors(SIZES, Some(Triple::Wasm32Wasi)),
        Vec::<String>::new()
    );
    assert_eq!(errors(SIZES, None), Vec::<String>::new());
    let four = "use som::mem;\n@assert(mem::size_of<usize>() == 4, \"4\");\nfn main() {}\n";
    assert_eq!(errors(four, Some(Triple::Wasm32Wasi)), Vec::<String>::new());
    assert_eq!(
        errors(four, None).len(),
        1,
        "8 bytes on the compiler's own system"
    );
}

#[test]
fn isize_limits_are_the_targets() {
    let limits = "
@assert(isize::MIN == -2147483648, \"MIN\");
@assert(isize::MAX == 2147483647, \"MAX\");
@assert(usize::MAX == 4294967295, \"usize::MAX\");
fn main() {}
";
    assert_eq!(
        errors(limits, Some(Triple::Wasm32Wasi)),
        Vec::<String>::new()
    );
    assert_eq!(errors(limits, None).len(), 3);
}

const ABS: &str = "extern \"c\";\n@const N = c::abs(-42);\nfn main() -> i32 = N;\n";
const ATOI: &str = "extern \"c\";\n@const N = c::atoi(\"42\");\nfn main() -> i32 = N;\n";

#[test]
fn c_is_called_while_compiling_only_where_nothing_pointer_sized_crosses() {
    assert_eq!(errors(ABS, Some(Triple::Wasm32Wasi)), Vec::<String>::new());
    assert_eq!(errors(ATOI, None), Vec::<String>::new());
    let found = errors(ATOI, Some(Triple::Wasm32Wasi));
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("32-bit system"), "{found:?}");
}

/// What an editor, checking for every system, says some system doesn't have.
fn unavailable(source: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.som");
    std::fs::write(&path, source).unwrap();
    let options = Options {
        every_system: true,
        ..Options::default()
    };
    let analysis = analyze(&program_root(&path), &options);
    assert!(analysis.errors.is_empty(), "{:?}", analysis.errors);
    (analysis.warnings.iter())
        .filter(|w| match w {
            Warning::CantRun(w) => w.span().source.identifier().ends_with("main.som"),
            Warning::Unavailable(w) => w.span().source.identifier().ends_with("main.som"),
            _ => false,
        })
        .map(|w| w.to_diagnostic().message.plain())
        .collect()
}

const OPEN: &str = "fn open() -> i32 = c::socket(c::AF_INET, c::SOCK_STREAM, 0)";

#[test]
fn an_if_around_items_says_what_they_are_for() {
    let inside = format!(
        "use som::c\n@if !WEB {{ {OPEN}\n@test fn opens() {{ let _ = open() }} }}\nfn main() {{}}\n"
    );
    assert_eq!(unavailable(&inside), Vec::<String>::new());

    // Outside it, `open` isn't there on the web.
    let outside = format!("use som::c\n@if !WEB {{ {OPEN} }}\nfn main() {{ let _ = open() }}\n");
    assert_eq!(unavailable(&outside), ["`open` is not available on `web`"]);
    let guarded = format!(
        "use som::c\n@if !WEB {{ {OPEN} }}\nfn main() {{ @if !WEB {{ let _ = open() }} }}\n"
    );
    assert_eq!(unavailable(&guarded), Vec::<String>::new());
}

#[test]
fn an_else_around_items_is_for_the_other_systems() {
    // Each system has an `open`.
    let both = format!(
        "use som::c\n@if WEB {{ fn open() -> i32 = 0 }} else {{ {OPEN} }}\n\
         fn main() {{ let _ = open() }}\n"
    );
    assert_eq!(unavailable(&both), Vec::<String>::new());
    // The web is still in the `else`.
    let web_too = format!(
        "use som::c\n@if WINDOWS {{ fn open() -> i32 = 0 }} else {{ {OPEN} }}\n\
         fn main() {{ let _ = open() }}\n"
    );
    assert_eq!(unavailable(&web_too).len(), 1);
}

#[test]
fn what_follows_an_if_that_leaves_is_for_the_other_systems() {
    let program = |first: &str| {
        format!(
            "use som::c\nfn main() {{ {first}\nlet _ = c::socket(c::AF_INET, c::SOCK_STREAM, 0) }}\n"
        )
    };
    assert_eq!(
        unavailable(&program("@if WEB { return }")),
        Vec::<String>::new()
    );
    // It doesn't always leave, or it's another system that does.
    assert_eq!(
        unavailable(&program("@if WEB { if 1 > 2 { return } }")).len(),
        1
    );
    assert_eq!(unavailable(&program("@if WINDOWS { return }")).len(), 1);
}

#[test]
fn a_branch_left_out_after_an_if_that_leaves_is_for_the_other_systems() {
    // Whichever system this runs on, one of the two branches is left out.
    let program = |first: &str| {
        format!(
            "use som::c\nfn id() -> i32 {{ {first}\n\
             @if MACOS {{ return c::fork() }} else {{ return c::fork() }} }}\n\
             fn main() {{ let _ = id() }}\n"
        )
    };
    let leaves = "@if WINDOWS || WEB { return 0 }";
    assert_eq!(unavailable(&program(leaves)), Vec::<String>::new());
    assert!(!unavailable(&program("@if WEB { return 0 }")).is_empty());
}

#[test]
fn std_uses_the_c_library_only_where_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.som");
    std::fs::write(&path, "use som::io\nfn main() { io::println(\"\") }\n").unwrap();
    let options = Options {
        every_system: true,
        ..Options::default()
    };
    let analysis = analyze(&program_root(&path), &options);
    let found: Vec<String> = (analysis.warnings.iter())
        .filter(|w| matches!(w, Warning::CantRun(_) | Warning::Unavailable(_)))
        .map(|w| format!("{w:?}"))
        .collect();
    assert!(found.is_empty(), "{found:?}");
}

/// `Http`, with `members` in its impl block.
fn http(members: &str, main: &str) -> String {
    format!(
        "use som::c\nstruct Http {{ socket: i32 }}\nimpl Http {{ {members} }}\n\
         fn main() {{ {main} }}\n"
    )
}

const NEW: &str =
    "pub fn new() -> Self { Self { socket: c::socket(c::AF_INET, c::SOCK_STREAM, 0) } }";

#[test]
fn an_if_around_impl_members_says_what_they_are_for() {
    let guarded = format!("@if !WEB {{ {NEW} }}");
    let inside = http(&guarded, "@if !WEB { let _ = Http::new() }");
    assert_eq!(unavailable(&inside), Vec::<String>::new());
    // Outside it, `new` isn't there on the web.
    let outside = http(&guarded, "let _ = Http::new()");
    assert_eq!(unavailable(&outside).len(), 1);
    // Without the `@if`, `new` itself can't run there.
    let bare = http(NEW, "let _ = Http::new()");
    assert_eq!(unavailable(&bare).len(), 1);
}

#[test]
fn an_else_around_impl_members_is_for_the_other_systems() {
    let web = "pub fn on_web() -> Self { Self { socket: 0 } }";
    let other = http(
        &format!("@if WEB {{ {web} }} else {{ {NEW} }}"),
        "@if WEB { let _ = Http::on_web() } else { let _ = Http::new() }",
    );
    assert_eq!(unavailable(&other), Vec::<String>::new());
    // The web is still in the `else`.
    let web_too = http(
        &format!("@if WINDOWS {{ {web} }} else {{ {NEW} }}"),
        "@if !WINDOWS { let _ = Http::new() }",
    );
    assert_eq!(unavailable(&web_too).len(), 1);
}

#[test]
fn an_overload_of_an_impl_member_may_be_for_the_other_systems() {
    let numbered = "pub fn new(socket: i32) -> Self { Self { socket } }";
    let source = http(
        &format!("@if !WEB {{ {NEW} }} {numbered}"),
        "let _ = Http::new(1)",
    );
    assert_eq!(unavailable(&source), Vec::<String>::new());
}
