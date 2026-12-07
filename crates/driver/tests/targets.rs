//! What's worked out while compiling follows the system compiled for: a pointer and a
//! `usize` are 4 bytes on WebAssembly, 8 on the compiler's own (64-bit) system.

use som_driver::toolchain::{Target, Toolchain, Triple};
use som_driver::{Options, check};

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
