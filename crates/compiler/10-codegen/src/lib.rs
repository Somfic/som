//! Code generation: MIR to C.
//!
//! The output is a single self-contained C11 file (or, for a large program, several: see
//! `split.rs`), written to read like the
//! program it came from:
//!
//! | MIR                         | C                                                      |
//! |-----------------------------|--------------------------------------------------------|
//! | struct `geo::Point`         | `struct geo_Point { int32_t x; int32_t y; }`           |
//! | function `Point::sum`       | `static int32_t Point_sum(struct Point* self)`         |
//! | `&mut T` parameter          | `T* restrict`                                          |
//! | local                       | its som name, declared where first assigned            |
//! | temporary holding a call    | named after the function: `x = Vector_x(&v)`           |
//! | other temporary             | `_N`, if it isn't folded away                          |
//! | block `bbN`                 | a label, if anything jumps to it                       |
//! | place `(*self).0`           | `self->x`                                              |
//! | `StorageLive`/`StorageDead` | nothing                                                |
//!
//! A temporary that's used once is folded into that use: `_2 = a + b; _0 = _2;
//! return _0;` becomes `return a + b;`. It can wait past statements that don't
//! assign what it reads or write memory it reads; one holding a call can't
//! wait at all, so effects stay in order. C leaves the order of evaluation
//! within an expression open, and does arithmetic on small integer types in
//! `int`, so folding is limited to where neither can change the meaning (see
//! [`Use::allows`](fold::Use::allows)). Operands are parenthesized only where C's precedence
//! would group them differently.
//!
//! The C compiler lays out structs and handles calling conventions, so neither
//! appears here.

mod arith;
mod body;
mod c_types;
mod clock;
mod expr;
mod fold;
mod hot;
mod names;
mod profile;
mod threads;
mod runtime;
mod split;
mod stack;
mod types;

pub use hot::HOT_VAR;
pub use split::{Base, Emitted, Unit, emit_base, emit_c_after, emit_c_units};
use names::Names;
use som_mir::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenError {
    NoEntryPoint,
}

impl std::fmt::Display for CodegenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodegenError::NoEntryPoint => f.write_str("the program has no `main` function"),
        }
    }
}

pub fn emit_c(mir: &Mir) -> Result<String, CodegenError> {
    emit_c_with(mir, false, false)
}

/// The symbols of the C functions a declaration says are `@weak`: the program links without
/// them, so where a linker would refuse one that's missing, it's told to leave it.
pub fn weak_symbols(mir: &Mir) -> HashSet<String> {
    (mir.funcs.iter())
        .filter(|f| f.weak)
        .filter_map(|f| f.link_name.clone())
        .collect()
}

/// [`emit_c`], with each function timed if `profiling` (see `profile.rs`): only those
/// [`Mir::profiled`] says, with `--profile=<pattern>`. With `stack`, each keeps track of the calls
/// it makes (see `stack.rs`).
pub fn emit_c_with(mir: &Mir, profiling: bool, stack: bool) -> Result<String, CodegenError> {
    let (mut c, entry) = Emitter::new(mir, profiling, false)?;
    c.stack = stack;
    c.prelude();
    c.line(threads::runtime(mir));
    c.line(hot::runtime(mir));
    c.line(clock::runtime(mir, profiling));
    c.line(stack::runtime(mir, stack));
    c.line(runtime::compiler(mir));
    if profiling {
        c.profile_runtime();
    }
    c.structs();
    c.declarations();
    // The helpers the functions use go before them, once they're known.
    let helpers_at = c.out.len();
    let bodies = c.cpu_funcs().filter(|(_, func)| func.body.is_some()).count();
    for (i, (id, func)) in c.cpu_funcs().filter(|(_, func)| func.body.is_some()).enumerate() {
        if let Some(body) = &func.body {
            c.function(id, func, body);
        }
        som_base::progress::done(i + 1, bodies);
    }
    if profiling {
        c.profile_start();
    }
    c.main(entry);
    let helpers: String = c.helpers.borrow().values().cloned().collect();
    if !helpers.is_empty() {
        c.out.insert_str(helpers_at, &format!("{helpers}\n"));
    }
    Ok(c.out)
}

/// A function C is told of before its definition: its prototype, or an extern's declaration.
#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct Declaration {
    /// The function's C name.
    pub name: String,
    pub text: String,
    /// The structs its C prototype points to, which are declared before it.
    pub tags: Vec<String>,
    /// Defined by C, not by the program.
    pub external: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[derive(Default)]
pub(crate) struct Declared {
    pub tags: std::collections::BTreeSet<String>,
    pub items: Vec<Declaration>,
    /// The C functions among them, by name.
    externs: HashSet<String>,
}

struct Emitter<'a> {
    /// Whether the program is cut into units that are compiled apart (see `split.rs`): its
    /// functions are then not `static`, and the profiler isn't there.
    split: bool,
    mir: &'a Mir,
    names: Arc<Names>,
    /// Every function's C name, which a local's name mustn't be: made once, not for each function.
    function_names: Arc<HashSet<String>>,
    out: String,
    /// Definitions the code needs besides the program's, by name: shift helpers and the
    /// blocks of `string` literals.
    helpers: RefCell<BTreeMap<String, String>>,
    /// The C functions some declaration says are `@weak`, by their symbols.
    weak: Arc<HashSet<String>>,
    /// Each C function's type as C declares it, `@c_type`, by its symbol.
    c_types: Arc<HashMap<String, String>>,
    /// Whether each function is timed: `--profile`.
    profiling: bool,
    /// Whether each function keeps track of the calls it makes: `--stack`.
    stack: bool,
    /// Each function timed, by its number there: its name, and where it is.
    profile_sites: Vec<(String, String)>,
}

impl<'a> Emitter<'a> {
    /// An emitter for `mir`, and its entry point.
    fn new(mir: &'a Mir, profiling: bool, split: bool) -> Result<(Self, FuncId), CodegenError> {
        let (entry, _) = mir
            .funcs
            .own_with_ids()
            .find(|(_, f)| f.is_entry)
            .ok_or(CodegenError::NoEntryPoint)?;
        let names = Names::after(Names::default(), mir, 0).expect("nothing before it to clash with");
        Ok((Self::with(mir, names, HashMap::new(), &HashSet::new(), profiling, split), entry))
    }

    /// An emitter for `mir` with `names`; `c_types` are the C types of its base's C functions,
    /// `declared`, which the program's own declarations of the same ones don't change.
    fn with(
        mir: &'a Mir,
        names: Names,
        mut c_types: HashMap<String, String>,
        declared: &HashSet<String>,
        profiling: bool,
        split: bool,
    ) -> Self {
        // A C function declared in several places, some without its `@c_type`, is still one
        // function, declared once: each declaration gets the type one of them records.
        for (_, func) in mir.funcs.own_with_ids() {
            if let (Some(link), Some(c_type)) = (&func.link_name, &func.c_type)
                && !declared.contains(link)
            {
                c_types.entry(link.clone()).or_insert_with(|| c_type.clone());
            }
        }
        Emitter {
            split,
            mir,
            function_names: Arc::new(names.funcs.values().cloned().collect()),
            names: Arc::new(names),
            weak: Arc::new(weak_symbols(mir)),
            out: String::new(),
            helpers: RefCell::new(BTreeMap::new()),
            c_types: Arc::new(c_types),
            profiling,
            stack: false,
            profile_sites: Vec::new(),
        }
    }

    /// What makes emitters as this one is, with nothing written: for each thread that writes some of its
    /// functions.
    fn others(&self) -> impl Fn() -> Emitter<'a> + Sync + use<'a> {
        let (split, mir, profiling) = (self.split, self.mir, self.profiling);
        let (names, function_names) = (self.names.clone(), self.function_names.clone());
        let (weak, c_types) = (self.weak.clone(), self.c_types.clone());
        move || Emitter {
            split,
            mir,
            names: names.clone(),
            function_names: function_names.clone(),
            out: String::new(),
            helpers: RefCell::new(BTreeMap::new()),
            weak: weak.clone(),
            c_types: c_types.clone(),
            profiling,
            stack: false,
            profile_sites: Vec::new(),
        }
    }

    /// The functions the program runs: not the copies compiled for the GPU, which
    /// a shader request has already made WGSL of. Of a base, none.
    fn cpu_funcs(&self) -> impl Iterator<Item = (FuncId, &'a Function)> + use<'a> {
        let mir = self.mir;
        (mir.funcs.own_with_ids()).filter(move |(id, _)| !mir.gpu.contains(id))
    }

    fn line(&mut self, text: impl AsRef<str>) {
        self.out.push_str(text.as_ref());
        self.out.push('\n');
    }

    fn func_name(&self, id: FuncId) -> &str {
        &self.names.funcs[&id]
    }

    /// An extern's type as C declares it, if it has one that fits its som signature.
    pub(crate) fn c_type(&self, func: &Function) -> Option<som_lang::CFunctionType<'_>> {
        let c = som_lang::c_function_type(self.c_types.get(func.link_name.as_ref()?)?)?;
        (c.params.len() == func.params.len() && c.variadic == func.variadic).then_some(c)
    }

    fn signature(&self, id: FuncId, func: &Function, params: Option<&[String]>) -> String {
        // The C library's own prototype, so the C compiler knows the function for what it is.
        if params.is_none()
            && let Some(c) = self.c_type(func)
        {
            let mut params = match c.params.is_empty() {
                true => "void".to_string(),
                false => c.params.join(", "),
            };
            if c.variadic {
                params.push_str(", ...");
            }
            return format!("{} {}({params})", c.returns, self.func_name(id));
        }
        let params: Vec<String> = func
            .params
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let mut ty = self.ty(p);
                // The borrow checker makes sure nothing else reaches what a `&mut`
                // parameter points to while the call runs, which is what `restrict`
                // promises C. Extern functions keep the signature C declared.
                if func.link_name.is_none()
                    && let Ty::Ref { mutable: true, to } = self.mir.types.get(p)
                    && !matches!(self.mir.types.get(*to), Ty::Slice(_))
                {
                    ty.push_str(" restrict");
                }
                match params {
                    Some(names) => format!("{ty} {}", names[i + 1]),
                    None => ty,
                }
            })
            .collect();
        let mut params = if params.is_empty() {
            "void".into()
        } else {
            params.join(", ")
        };
        if func.variadic {
            params.push_str(", ...");
        }
        // Units compiled apart call each other, so none is `static`; `split.rs` makes the
        // small ones, which it gives each unit a copy of, `static inline`.
        let storage = if func.link_name.is_some() || self.split {
            ""
        } else {
            "static "
        };
        format!(
            "{storage}{} {}({params})",
            self.ret_ty(func),
            self.func_name(id)
        )
    }

    /// The C functions the program calls, then its own functions, each with its som name.
    /// A JavaScript function is a WebAssembly import: from its module, by its name.
    fn declarations(&mut self) {
        let declared = self.declared(None);
        for tag in &declared.tags {
            self.line(format!("struct {tag};"));
        }
        let mut any = false;
        for decl in declared.items.iter().filter(|d| d.external) {
            self.line(&decl.text);
            any = true;
        }
        if any {
            self.line("");
        }
        for decl in declared.items.iter().filter(|d| !d.external) {
            self.line(&decl.text);
        }
        self.line("");
    }

    /// What C is told of the functions `base` hasn't told it of: the structs its prototypes point to, then each
    /// function's declaration.
    fn declared(&self, base: Option<&Declared>) -> Declared {
        let mut declared = Declared::default();
        let mut externs = base.map_or_else(HashSet::new, |base| base.externs.clone());
        // The structs C prototypes point to, declared first so each names the same one.
        for (_, func) in self.cpu_funcs() {
            if let Some(c) = self.c_type(func) {
                for ty in c.params.iter().chain([&c.returns]) {
                    declared.tags.extend(som_lang::c_struct_tags(ty).map(str::to_string));
                }
            }
        }
        for (id, func) in self.cpu_funcs() {
            // Two modules can declare the same C function; declare it once.
            if let Some(link) = &func.link_name
                && externs.insert(self.func_name(id).to_string())
            {
                let decl = self.signature(id, func, None);
                let text = match js_module(func) {
                    Some(module) => format!(
                        "__attribute__((import_module(\"{module}\"), import_name(\"{link}\"))) {decl};"
                    ),
                    // `@weak`: linked without it, its address is null.
                    None if self.weak.contains(link) => format!("__attribute__((weak)) {decl};"),
                    None => format!("{decl};"),
                };
                let tags = match self.c_type(func) {
                    Some(c) => (c.params.iter().chain([&c.returns]))
                        .flat_map(|ty| som_lang::c_struct_tags(ty).map(str::to_string))
                        .collect(),
                    None => Vec::new(),
                };
                declared.items.push(Declaration {
                    name: self.func_name(id).to_string(),
                    text,
                    tags,
                    external: true,
                });
            }
        }
        for (id, func) in self.cpu_funcs() {
            if func.link_name.is_none() {
                let decl = self.signature(id, func, None);
                declared.items.push(Declaration {
                    name: self.func_name(id).to_string(),
                    text: format!("{decl}; // {}", func.name),
                    tags: Vec::new(),
                    external: false,
                });
            }
        }
        declared.externs = externs;
        declared
    }

    fn main(&mut self, entry: FuncId) {
        let func = self.mir.func(entry);
        let call = format!("{}()", self.func_name(entry));
        self.line("int main(int argc, char** argv) {");
        self.line("    som_argc = argc;");
        self.line("    som_argv = argv;");
        if self.profiling {
            self.line("    som_profile_begin();");
        }
        // WASI starts a program in `/`: relative paths are from where it was started, as
        // elsewhere, once it's moved to `$PWD`. Declared under names of their own, so they
        // don't clash with the program's own declarations of them.
        self.line("#ifdef __wasi__");
        self.line("    {");
        self.line("        extern char* som_getenv(const char*) __asm__(\"getenv\");");
        self.line("        extern int som_chdir(const char*) __asm__(\"chdir\");");
        self.line("        const char* pwd = som_getenv(\"PWD\");");
        self.line("        if (pwd) som_chdir(pwd);");
        self.line("    }");
        self.line("#endif");
        let code = if let Some(exit) = self.mir.main_exit
            && self
                .mir
                .funcs
                .get(exit)
                .is_some_and(|f| f.params.first() == Some(&func.ret))
        {
            // `fn main() -> !`: 0, or 1 having said why it failed.
            format!("{}({call})", self.func_name(exit))
        } else if self.is_unit(func.ret) {
            self.line(format!("    {call};"));
            "0".to_string()
        } else {
            format!("(int){call}")
        };
        if self.mir.threaded {
            // Before the program's libraries clean up after themselves, which they do on the way
            // out of `main`: a task may be in the middle of one, a GPU's driver say. The web has
            // no threads.
            self.line(format!("    int code = {code};"));
            self.line("#ifndef __wasm__");
            self.line("    extern void som_threads_close_jobs(void);");
            self.line("    som_threads_close_jobs();");
            self.line("#endif");
            self.line("    return code;");
        } else {
            self.line(format!("    return {code};"));
        }
        self.line("}");
    }
}

/// The file name of the JavaScript module `func` is from, if it's one of a module's:
/// `canvas.js` of `extern "canvas.js" { … }`.
pub(crate) fn js_module(func: &Function) -> Option<&str> {
    let library = func.library.as_ref()?;
    let name = library.file_name()?.to_str()?;
    som_lang::is_js_module(name).then_some(name)
}
