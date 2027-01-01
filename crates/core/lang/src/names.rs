pub const PRELUDE_MODULE: &str = "som";
pub const ENTRY_POINT: &str = "main";
pub const SELF_VALUE: &str = "self";
/// What a function gives, as its `@contract` name it.
pub const RESULT: &str = "result";
/// `each .places` in a `@contract`, and `@unchanged each`: said of every element. Only a word
/// there: a variable can be called `each`.
pub const EACH: &str = "each";
pub const SELF_TYPE: &str = "Self";


/// At a package's root: what it is, worked out while compiling, as a `Package`.
pub const PACKAGE_FILE: &str = "@package.som";
/// The module `@package.som` sees without a `use`: `Package`, `local`, `git`.
pub const PACKAGE_MODULE: [&str; 2] = ["som", "package"];
/// The function `@package.som`'s loose statements are the body of, giving its `Package`.
pub const PACKAGE_FN: &str = "@package";
/// The function giving that `Package` as its `written` prop writes it, for the compiler
/// to read.
pub const PACKAGE_TEXT_FN: &str = "@package text";
/// Next to a program's `@package.som`: the commit each git repository its packages come
/// from was fetched at, so it's the same each time, until `som package update`.
pub const LOCK_FILE: &str = "@package.lock";
/// In a program's folder or one above it: the git repositories whose packages are used from a
/// folder of this computer instead, to change them and the program together.
pub const LOCAL_FILE: &str = "@package.local";
/// Next to a program's `main.som`: what building it makes, executables and all.
pub const BUILD_DIR: &str = ".build";
/// In the build folder: the som source generated from C headers (`raylib.som`).
pub const IMPORTS_DIR: &str = "imports";
/// The C library, which `extern "c";` also `use`s.
pub const LIBC_MODULE: &str = "som::c";

/// What the module of a library imported with `extern` is named after: `extern::raylib`, so that no
/// library or module of the program, `use raylib from "…"`, is the same name, all of them being in
/// one list. `raylib::init_window` still names it, where nothing else is `raylib`.
pub const EXTERN_MODULE_PREFIX: &str = "extern::";
/// The `extern "wgsl"` blocks declaring WGSL's built-in functions, which only the GPU has:
/// not a library to link.
pub const GPU_BUILTINS_LIBRARY: &str = "wgsl";
/// What ends the name of a JavaScript module, `extern "canvas.js" { … }`, whose functions
/// only a program built for the web has: the page gives them to it.
pub const JS_EXTENSION: &str = ".js";

/// Whether `extern "library"` names a JavaScript module rather than a C library.
pub fn is_js_module(library: &str) -> bool {
    library.ends_with(JS_EXTENSION)
}
/// `som::GPU`: whether the code is compiled for the GPU, in `@if GPU { … }`.
pub const GPU_CONST: &str = "GPU";
/// `som::PROFILING`: whether the program is built with `--profile`, in `@if PROFILING { … }`.
pub const PROFILING_CONST: &str = "PROFILING";
/// `som::GPU_SUPPORTS_RAY_QUERIES`: whether the code is compiled for a GPU that traces rays
/// itself, in `@if GPU_SUPPORTS_RAY_QUERIES { … }`. Only ever so in a shader's copy for one.
pub const GPU_SUPPORTS_RAY_QUERIES_CONST: &str = "GPU_SUPPORTS_RAY_QUERIES";
/// `test::return`: the type function `test` gives, where a type is written.
pub const RETURN_PART: &str = "return";
/// The struct a function that `yields` gives, a coroutine, `loads::Coroutine`.
pub const COROUTINE_TYPE: &str = "Coroutine";
/// The last thing it yielded.
pub const NOW_FIELD: &str = "now";
/// Its first field, a name no code can write: 0 before it starts, the number of the `yield` it's stopped at, or
/// [`COROUTINE_DONE`]. The second says whether it's being dropped half way.
pub const COROUTINE_PLACE: &str = " place";
pub const COROUTINE_DONE: u32 = u32::MAX;
/// Read as a keyword only in the body of a function that `yields`, and that only after what one gives.
pub const YIELD_KEYWORD: &str = "yield";
pub const YIELDS_KEYWORD: &str = "yields";
const DEFAULT: &str = "@default ";
/// The function a struct field's or a parameter's default is kept as: `about: string = ""` is
/// `@default about`, a name nothing can write.
pub fn default_name(field: &str) -> String {
    format!("{DEFAULT}{field}")
}

pub fn is_default_name(name: &str) -> bool {
    name.starts_with(DEFAULT)
}

pub const LEN: &str = "len";
/// How many slots a `*[T]` has.
pub const CAPACITY: &str = "capacity";
pub const BYTES: &str = "bytes";

pub fn is_std_module(name: &str) -> bool {
    name == PRELUDE_MODULE
        || name
            .strip_prefix(PRELUDE_MODULE)
            .is_some_and(|rest| rest.starts_with("::"))
}
/// `impl Hash for Stack where T is Hash`: read as a keyword only after an impl's target or a function's signature.
pub const WHERE_KEYWORD: &str = "where";
/// `T is Hash`: read as a keyword only after a type parameter's name.
pub const IS_KEYWORD: &str = "is";
/// The function that makes an attribute's struct of what `@Range(0, 120)` gives it, field by
/// field: a name nothing can write.
pub const ATTRIBUTE_NEW: &str = "@new";
const ATTRIBUTE_VALUE: &str = "@default @";

/// The function that gives what `@Range(0, 120)` is, above a field: a name nothing can write, kept
/// from what's shown as a default's is.
pub fn attribute_value_name(attribute: &str) -> String {
    format!("{ATTRIBUTE_VALUE}{attribute}")
}

/// The attribute whose value the function `name` gives, if it's one of those.
pub fn attribute_of_value(name: &str) -> Option<&str> {
    name.strip_prefix(ATTRIBUTE_VALUE)
}
/// What asking for a shader that isn't known while compiling fails with.
pub const SHADER_BY_NAME: &str =
    "a shader is asked for by its name, `shader::fragment(wobble)`, or written as a closure";
