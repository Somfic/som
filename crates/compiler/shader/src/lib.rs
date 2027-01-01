//! Shaders: a vertex, fragment or compute shader and what it calls, from MIR to WGSL, the
//! language WebGPU takes. A shader is an ordinary function otherwise: it runs on the CPU too,
//! so it can be tested there.
//!
//! | MIR                             | WGSL                                                  |
//! |---------------------------------|-------------------------------------------------------|
//! | struct, enum, optional, range   | struct (an enum's tag is a `u32`)                     |
//! | `[T; N]`                        | `array<T, N>`                                         |
//! | `usize`                         | `u32`: the GPU's integers are 32 bits                 |
//! | `&T` parameter                  | `T`: a copy, as nothing changes it while the call runs |
//! | `&mut T` parameter              | `ptr<function, T>`                                    |
//! | local reference                 | the place it refers to, written out where it's used   |
//! | one block                       | its statements                                        |
//! | `if`, `while`, `loop`, `match`  | `if` and `loop` with `break`/`continue` (see [`structure`]) |
//! | any other jumps                 | a `switch` on the block, in a loop                    |
//! | `som::wgsl::sin`, …             | WGSL's own `sin`, …: std's math is `@if GPU` on them  |
//!
//! What the GPU has no way to do (text, pointers, memory, 64-bit numbers, calling C, failing,
//! calling itself) is an error, said where the shader reaches it and through which calls.

mod body;
mod builtins;
mod compute;
mod entry;
mod error;
mod names;
mod structure;
mod types;
mod uniform_ifs;
mod uniformity;
mod validate;
mod variant;
mod vertex;

pub use compute::WORKGROUP;
pub use error::ShaderError;

/// With `--profile`, how many counters each shader has at most, read back by the host from
/// `@group(2) @binding(0)`: of calls and loops, and of the ways of `if`s (see [`uniform_ifs`]).
pub const TALLIES_COUNTED: usize = CALLS_COUNTED + 2 * uniform_ifs::MOST;
const CALLS_COUNTED: usize = 64;

/// Adds one to a counter: `som_tally(3u)`.
pub(crate) const TALLY: &str = "som_tally";
/// The counters, where the host reads them back.
pub(crate) const TALLIES: &str = "som_tallies";
/// A kernel's group's own counters, added to [`TALLIES`] once at its end, as the same
/// counter added to by every thread at once would hold them all up; and how many there are.
pub(crate) const TALLIED: &str = "som_tallied";
pub(crate) const TALLIED_LEN: &str = "som_tallied_len";

/// The line that tells the host a shader reads its list of textures, by a `shader::Texture` that isn't one of its
/// uniforms: it binds the list at `@group(1) @binding(0)`.
pub(crate) const LISTED: &str = "// textures\n";

use som_base::{Notes, reason};
use error::Problem;
use som_base::Span;
use som_base::message::code;
use som_base::msg;
use som_lang::Stage;
use som_mir::*;
use std::collections::{HashMap, HashSet};

/// `name` without its modules: `som::data::Vector<4, f32>` is `Vector<4, f32>`, and
/// `som::io::println<som::data::string>` is `println<string>`.
pub(crate) fn short(name: &str) -> String {
    let mut out = String::new();
    let mut word = String::new();
    for c in name.chars().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() || c == '_' || c == ':' {
            word.push(c);
            continue;
        }
        // A path: its last segment, and the type before it for a method, `Vector::x`.
        let segments: Vec<&str> = word.split("::").collect();
        let keep = match segments.as_slice() {
            [.., owner, _] if owner.starts_with(char::is_uppercase) => 2,
            _ => 1,
        };
        out.push_str(&segments[segments.len().saturating_sub(keep)..].join("::"));
        word.clear();
        out.push(c);
    }
    out.pop();
    out
}

/// A function as messages name it: without its modules or type arguments.
pub fn short_fn(name: &str) -> String {
    let short = short(name);
    match short.find('<') {
        Some(at) => short[..at].to_string(),
        None => short,
    }
}

/// The first line of function `span`, before its body: where to point at the function as a
/// whole.
pub(crate) fn head(span: &Span) -> Span {
    let content = span.source.content();
    let text = &content[span.start_offset..span.start_offset + span.length];
    let end = text.find(['{', '\n']).unwrap_or(text.len());
    let end = text[..end].trim_end().len().max(1).min(text.len());
    Span::from_range(
        span.start_offset..span.start_offset + end,
        span.source.clone(),
    )
}

/// The WGSL source of shader `entry`, for WebGPU: entry points `vs_main` and `fs_main` for a
/// fragment shader, `cs_main` for a kernel. The uniforms are in one buffer, a texture's
/// sampler apart (see [`entry`]).
pub fn wgsl(mir: &Mir, entry: FuncId) -> Result<String, Vec<ShaderError>> {
    wgsl_with(mir, entry, &mut |_| {
        unreachable!("constants are worked out before shaders")
    })
}

/// [`wgsl`], while constants are still being worked out: `@shader(f)` in a constant's
/// initializer. `work_out` gives the value of the `@const` whose initializer is the function
/// it's given, or `None` if it can't be worked out, which has been reported; the shader then
/// fails with no errors of its own.
pub fn wgsl_with(
    mir: &Mir,
    entry: FuncId,
    work_out: &mut dyn FnMut(FuncId) -> Option<ConstKind>,
) -> Result<String, Vec<ShaderError>> {
    let mut t = translate(mir, entry, work_out, HashSet::new());
    // Constants Metal can't have at the top: each shader's own copy instead (see
    // `validate::metal_breaks`).
    let mut parsed = validate::parse(&t.source);
    let breaks = parsed.as_ref().map_or_else(|_| Vec::new(), validate::metal_breaks);
    if !breaks.is_empty() && !t.translator.unknown && t.translator.errors.is_empty() {
        let private = (t.translator.const_names.iter())
            .filter(|(_, name)| breaks.contains(*name))
            .map(|(&init, _)| init)
            .collect();
        drop(t);
        t = translate(mir, entry, work_out, private);
        parsed = validate::parse(&t.source);
    }
    let Translated { mut translator, source } = t;
    if translator.unknown {
        return Err(Vec::new());
    }
    let mut errors = std::mem::take(&mut translator.errors);
    // The same problem reached from two places, said once.
    let mut seen = Vec::new();
    errors.retain(|e| {
        let key = (e.span.clone(), e.message.clone());
        let new = !seen.contains(&key);
        seen.push(key);
        new
    });
    if !errors.is_empty() {
        return Err(errors);
    }
    let checked = parsed.and_then(|module| {
        validate::validate(&module, &source)?;
        Ok(translator.variants_line(&module))
    });
    let variants = match checked {
        Ok(line) => line,
        Err(invalid) => {
        let func = &mir.funcs[entry];
        let bug = "this is a bug in som's shader compiler, not the program. naga says: ";
        let notes = reason(match invalid.line {
            Some((n, text)) => msg![
                bug,
                invalid.words,
                ", at line ",
                n.to_string(),
                " of ",
                som_base::message::command("som build --emit wgsl=-"),
                ": ",
                code(text)
            ],
            None => msg![
                bug,
                invalid.words,
                " (",
                som_base::message::command("som build --emit wgsl=-"),
                " prints the WGSL)"
            ],
        });
        return Err(vec![ShaderError {
            shader: short_fn(&func.name),
            message: msg!["the WGSL made for this shader is invalid"],
            span: head(&func.span),
            label: msg!["compiled from here"],
            notes,
            calls: Vec::new(),
        }]);
        }
    };
    Ok(format!("{}\n{variants}{source}", label(&mir.funcs[kernel_of(mir, entry)])))
}

/// The line a shader's WGSL starts with: where its entry is written, `// main.som:144`, and
/// what it's called. What a profile names its passes by, and a GPU debugger shows.
fn label(entry: &som_mir::Function) -> String {
    let at = format!("// {}", place(&entry.span));
    // A closure's name is only where it is again.
    match is_closure(&entry.name) {
        true => at,
        false => format!("{at} {}", short_fn(&entry.name)),
    }
}

/// The closure a shader is written as, where its entry is a library's closure that only hands each thread to it: `fill`'s, which works out
/// each thread's pixel and calls the one it was given. Down the closures each entry calls alone, the first written in another folder than
/// the entry: the entry itself where there's none.
fn kernel_of(mir: &Mir, entry: FuncId) -> FuncId {
    let folder = |f: FuncId| {
        let file = mir.funcs[f].span.source.identifier();
        std::path::Path::new(file).parent().map(|p| p.to_path_buf())
    };
    let home = folder(entry);
    let mut at = entry;
    // A wrapper wraps a wrapper (`update` hands `fill` a closure of its own), but not many deep.
    for _ in 0..8 {
        if !is_closure(&mir.funcs[at].name) {
            break;
        }
        let Some(body) = &mir.funcs[at].body else { break };
        let called: HashSet<FuncId> = (body.blocks.iter())
            .flat_map(|b| &b.stmts)
            .filter_map(|s| match &s.kind {
                StatementKind::Assign(_, Rvalue::Call { func, .. }) if is_closure(&mir.funcs[*func].name) => Some(*func),
                _ => None,
            })
            .collect();
        let [only] = called.into_iter().collect::<Vec<_>>()[..] else { break };
        if folder(only) != home {
            return only;
        }
        at = only;
    }
    entry
}

/// Whether a function is a closure, which has no name but where it's written.
fn is_closure(name: &str) -> bool {
    short_fn(name).starts_with("closure")
}

/// Where `span` starts: `main.som:144`.
pub(crate) fn place(span: &Span) -> String {
    let file = std::path::Path::new(span.source.identifier())
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    format!("{file}:{}", span.start.line)
}

struct Translated<'a> {
    translator: Translator<'a>,
    source: String,
}

/// Shader `entry` translated, declaring the `@const`s initialized by `private` as
/// `var<private>`s rather than `const`s.
fn translate<'a>(
    mir: &'a Mir,
    entry: FuncId,
    work_out: &'a mut dyn FnMut(FuncId) -> Option<ConstKind>,
    private: HashSet<FuncId>,
) -> Translated<'a> {
    let mut translator = Translator {
        mir,
        entry,
        work_out,
        worked_out: HashMap::new(),
        unknown: false,
        consts: Vec::new(),
        const_names: HashMap::new(),
        private,
        image_widths: HashMap::new(),
        atomics: HashMap::new(),
        ray_queries: false,
        position_width: false,
        runs_counted: false,
        waits: false,
        workgroup: Vec::new(),
        textures: HashMap::new(),
        loads: HashMap::new(),
        wide: std::collections::HashSet::new(),
        reading_wide: false,
        writing_to: compute::OUT.to_string(),
        bindings: 0,
        structs: Vec::new(),
        struct_names: HashMap::new(),
        matrix_fns: HashMap::new(),
        uniform_items: std::collections::HashSet::new(),
        func_names: HashMap::new(),
        entry_bound: Vec::new(),
        uniform_nodes: HashMap::new(),
        queued: HashSet::new(),
        // What's around a shader.
        used: [
            "SomVertex",
            "SomUniforms",
            vertex::VARYINGS,
            entry::TARGETS,
            "som_u",
            body::SAMPLER,
            body::SAMPLER_SMOOTH,
            body::TEXTURES,
            "vs_main",
            "fs_main",
            "cs_main",
            TALLY,
            TALLIES,
            TALLIED,
            TALLIED_LEN,
        ]
        .map(String::from)
        .into(),
        uniforms: None,
        uniform_paths: HashMap::new(),
        reached: HashMap::new(),
        queue: Vec::new(),
        calls: Vec::new(),
        functions: Vec::new(),
        errors: Vec::new(),
        counting: mir.profiled(&mir.func(entry).name) && mir.stages.get(&entry) != Some(&Stage::Vertex),
        tallies: Vec::new(),
        uniform_ifs: Vec::new(),
        variants: Vec::new(),
    };
    let source = translator.run();
    Translated { translator, source }
}

/// Parameters of a function bound to the uniforms, each by its index and the path of the part
/// of the uniforms it refers to: they aren't passed, and are read from the uniforms where they
/// are.
pub(crate) type Bound = Vec<(usize, String)>;

/// How a part of the uniforms is read.
#[derive(Clone, Debug)]
pub(crate) struct UniformNode {
    /// Its type in the program.
    pub ty: TypeId,
    /// The whole of it, as a value: `som_u.time`, or a struct made from its members.
    pub value: String,
    pub kind: UniformKind,
}

#[derive(Clone, Debug)]
pub(crate) enum UniformKind {
    /// A struct of the program's own, or the uniforms: each field another node.
    Struct,
    /// A member read as it is, `value`: what's inside it too, `som_u.camera_pos.x`. A texture
    /// or buffer's global too.
    Member,
    /// Read only as a whole: a `bool`, held as a `u32`.
    Whole,
    /// An array whose items are 16 bytes apart: item `i` is `som_u.glyphs[i]` and `swizzle`.
    Slots {
        member: String,
        swizzle: &'static str,
    },
    /// A matrix: column `i` is `som_u.model[i]` and `swizzle`.
    Columns {
        member: String,
        swizzle: &'static str,
    },
}

pub(crate) struct Translator<'a> {
    pub mir: &'a Mir,
    entry: FuncId,
    /// Gives a `@const`'s value, by its initializer, if it's still `Pending`.
    work_out: &'a mut dyn FnMut(FuncId) -> Option<ConstKind>,
    /// What `work_out` gave, by initializer.
    worked_out: HashMap<FuncId, Option<ConstKind>>,
    /// The uniforms that pick which version of it is run (`@variant`), in order.
    variants: Vec<variant::Variant>,
    /// A constant couldn't be worked out: the shader can't be made.
    unknown: bool,
    /// Declarations of the `@const`s used, each once.
    consts: Vec<String>,
    /// Each `@const` declared, by its initializer: its name in WGSL.
    const_names: HashMap<FuncId, String>,
    /// The `@const`s, by initializer, declared as `var<private>`: each invocation's own copy,
    /// made where it starts, rather than one for the whole program.
    pub private: HashSet<FuncId>,
    /// Each image among the uniforms, by its storage buffer's global: where its width is read.
    pub image_widths: HashMap<String, String>,
    /// Each `Atomic` among the uniforms, by its global: `u32` or `i32`, what it holds.
    pub atomics: HashMap<String, String>,
    /// An `Accelerated` is among the uniforms: WGSL's ray queries are enabled.
    pub ray_queries: bool,
    /// The kernel is given positions in the image it fills: its width is the last uniform.
    pub position_width: bool,
    /// The kernel gives nothing, so fills no buffer: how many times it runs is the last uniform.
    pub runs_counted: bool,
    /// It waits at a barrier somewhere: every thread of a group runs it, to reach it.
    pub waits: bool,
    /// The `var<workgroup>`s of its `Shared` memory.
    pub workgroup: Vec<String>,
    /// Each texture and buffer among the uniforms, by its path (`camera.sky`): the global
    /// it's bound to.
    pub textures: HashMap<String, String>,
    /// The function reading each storage buffer's items, by the buffer's global.
    loads: HashMap<String, String>,
    /// The buffers read 16 bytes at a time, as `array<vec4<u32>>`: those whose items are a
    /// multiple of 16 bytes and that nothing writes.
    pub(crate) wide: std::collections::HashSet<String>,
    /// Set while a wide buffer's load function is made: its words are read from the 16-byte
    /// parts it loaded first, `w0` on.
    reading_wide: bool,
    /// The buffer an item's store function writes: the kernel's own, or a `shader::Scattered`'s
    /// while its `set` function is made.
    writing_to: String,
    /// How many textures and buffers are bound after the sampler.
    bindings: usize,
    /// Struct declarations, each after those it's made of.
    pub structs: Vec<String>,
    pub struct_names: HashMap<TypeId, String>,
    /// Each `Matrix` struct's two functions, declared among the structs: to WGSL's own
    /// `matCxR<f32>` and back.
    pub matrix_fns: HashMap<TypeId, (String, String)>,
    /// Structs in an array among the uniforms, or in one of those: declared aligned to 16, as a
    /// uniform buffer lays out a struct.
    pub uniform_items: std::collections::HashSet<TypeId>,
    func_names: HashMap<(FuncId, Bound), String>,
    /// The shader's own parameters bound to the uniforms: its `&U`.
    pub entry_bound: Bound,
    /// Where each part of the uniforms is read from, by its path (`""` for all of them,
    /// `camera`, `camera.pos`).
    pub uniform_nodes: HashMap<String, UniformNode>,
    /// The functions queued or translated, each with what it's bound to.
    queued: HashSet<(FuncId, Bound)>,
    /// Names given to structs and functions.
    used: HashSet<String>,
    /// The shader's struct of uniforms: its textures and buffers are globals of their own,
    /// not members, since WGSL can't make a struct holding one.
    pub uniforms: Option<TypeId>,
    /// The uniforms' struct and each struct of the program's own inside it, with where it is
    /// among the uniforms (`""` for the uniforms, `camera.` for a field): their textures
    /// are read from there. `None` for one the uniforms hold twice, which has no one place.
    pub uniform_paths: HashMap<TypeId, Option<String>>,
    /// How each function the shader reaches is first reached: by which function, where.
    reached: HashMap<FuncId, (FuncId, Span)>,
    queue: Vec<(FuncId, Bound)>,
    /// Every call between the shader's functions, for finding any that call themselves.
    calls: Vec<(FuncId, FuncId, Span)>,
    /// Each function's prototype and definition.
    functions: Vec<(String, String)>,
    errors: Vec<ShaderError>,
    /// With `--profile`, it counts the calls and loops it runs, for the host to read back: not
    /// a vertex shader, which can't write to a buffer.
    pub counting: bool,
    /// What each counter counts, by its number: `fn radiance main.som:150`, `loop radiance
    /// main.som:160`.
    tallies: Vec<String>,
    /// With `--profile`, its `if`s that go by a uniform.
    uniform_ifs: Vec<uniform_ifs::UniformIf>,
}

impl Translator<'_> {
    fn run(&mut self) -> String {
        let main = match self.mir.stages.get(&self.entry) {
            None => {
                let func = &self.mir.funcs[self.entry];
                self.fail(
                    self.entry,
                    Problem {
                        // Its stage is set where it's asked for, so this is the compiler's.
                        message: msg![code(short_fn(&func.name)), " isn't asked for as a shader"],
                        span: head(&func.span),
                        label: "defined here".into(),
                        notes: Notes::default(),
                    },
                );
                return String::new();
            }
            Some(Stage::Vertex) => self.vertex(),
            Some(Stage::Fragment) => self.fragment(),
            Some(Stage::Compute) => {
                // Each barrier reached by every thread of a group, as WGSL needs.
                if let Err(problem) = uniformity::check(self.mir, self.entry) {
                    self.fail(self.entry, problem);
                    return String::new();
                }
                self.compute()
            }
        };
        // What's inside can't be said to be wrong for a shader that's wrong outside.
        if !self.errors.is_empty() {
            return String::new();
        }
        let entry = (self.entry, self.entry_bound.clone());
        self.queued.insert(entry.clone());
        self.queue.push(entry);
        while let Some((func, bound)) = self.queue.pop() {
            self.function(func, bound);
        }
        self.recursion();
        self.count_uniform_ifs();

        // What each counter counts first, where the profiler reads it: before any code.
        let mut out = String::new();
        let (said, tallies) = match self.counting {
            true => self.tallies(),
            false => Default::default(),
        };
        // With `--profile`, what each of its threads is, for the profile to tell its time by, and
        // what kind of shader it is.
        if self.mir.profiling {
            let each = match self.mir.stages.get(&self.entry) {
                Some(Stage::Fragment) => "pixel",
                Some(Stage::Compute) if self.position_width => "pixel",
                Some(Stage::Compute) => "element",
                _ => "vertex",
            };
            out.push_str(&format!("// each: {each}\n"));
            let stage = match self.mir.stages.get(&self.entry) {
                Some(Stage::Fragment) => "fragment",
                Some(Stage::Compute) => "compute",
                _ => "vertex",
            };
            out.push_str(&format!("// stage: {stage}\n"));
        }
        out.push_str(&said);
        // It reads the host's list of textures, which the host then binds.
        let listed = self.functions.iter().any(|(_, f)| f.contains(body::TEXTURES));
        if listed {
            out.push_str(LISTED);
        }
        // A directive, before everything declared.
        if self.ray_queries {
            out.push_str("enable wgpu_ray_query;\n");
        }
        // `textureSample` judges which mipmap level from the pixels beside, so WGSL insists
        // every pixel of a triangle gets to it, and fails a shader it can't see that of. A
        // shader says it does by calling `sample_smooth`, and its being right is left to it, as
        // in GLSL, not made to fail one that is.
        let derivatives = self.functions.iter().any(|(_, f)| f.contains("textureSample("))
            || main.main.contains("textureSample(");
        if derivatives {
            out.push_str("diagnostic(off, derivative_uniformity);\n");
        }
        for s in &self.structs {
            out.push_str(s);
            out.push('\n');
        }
        for c in &self.consts {
            out.push_str(c);
            out.push('\n');
        }
        if !self.consts.is_empty() {
            out.push('\n');
        }
        out.push_str(&main.globals);
        if listed {
            out.push_str(&entry::texture_list(&main.globals));
        }
        out.push_str(&self.wgsl_variants());
        out.push_str(&tallies);
        for shared in &self.workgroup {
            out.push_str(shared);
            out.push('\n');
        }
        out.push('\n');
        // WGSL needs nothing declared before it's used.
        for (_, definition) in &self.functions {
            out.push_str(definition);
            out.push('\n');
        }
        match (&main.waiting, self.waits) {
            (Some(waiting), true) => out.push_str(waiting),
            _ => out.push_str(&main.main),
        }
        out
    }

    /// With `--profile`, the statement adding one to the counter of what `label` says ran,
    /// `fn radiance main.som:150`: `None` without, or once every counter counts something.
    pub(crate) fn tally(&mut self, label: String) -> Option<String> {
        if !self.counting {
            return None;
        }
        let k = match self.tallies.iter().position(|l| *l == label) {
            Some(k) => k,
            None if self.tallies.len() < CALLS_COUNTED => {
                self.tallies.push(label);
                self.tallies.len() - 1
            }
            None => return None,
        };
        Some(format!("{TALLY}({k}u);"))
    }

    /// With `--profile`, what each counter counts, said at the top for the profiler, and the
    /// counters: a kernel's group adds to its own, and to the host's at its end (see
    /// `compute.rs`).
    fn tallies(&self) -> (String, String) {
        let said: String = self.tallies.iter().map(|l| format!("// count: {l}\n")).collect();
        let mut globals =
            format!("@group(2) @binding(0) var<storage, read_write> {TALLIES}: array<atomic<u32>>;\n");
        let counted = match self.mir.stages.get(&self.entry) {
            Some(Stage::Compute) => {
                globals.push_str(&format!(
                    "const {TALLIED_LEN} = {}u;\nvar<workgroup> {TALLIED}: array<atomic<u32>, {TALLIED_LEN}>;\n",
                    self.tallies.len().max(1)
                ));
                TALLIED
            }
            _ => TALLIES,
        };
        globals.push_str(&format!(
            "fn {TALLY}(k: u32) {{\n    atomicAdd(&{counted}[k], 1u);\n}}\n"
        ));
        (said, globals)
    }

    /// `base`, or with a number after it if that's taken.
    pub(crate) fn unique(&mut self, base: String) -> String {
        let mut name = base.clone();
        let mut n = 2;
        while names::is_reserved(&name) || !self.used.insert(name.clone()) {
            name = format!("{base}_{n}");
            n += 1;
        }
        name
    }

    /// The name of `func`, with parameters `bound` to the uniforms: a copy of its own.
    pub(crate) fn func_name(&mut self, func: FuncId, bound: &Bound) -> String {
        let key = (func, bound.clone());
        if let Some(name) = self.func_names.get(&key) {
            return name.clone();
        }
        // WGSL's own functions can't be declared again: `sin`, `mix`, `length`.
        let base = format!("f_{}", names::ident(&self.mir.funcs[func].name));
        let name = self.unique(match bound.is_empty() {
            true => base,
            false => format!("{base}_u"),
        });
        self.func_names.insert(key, name.clone());
        name
    }

    /// `callee` is called by `caller` at `span`, with parameters `bound` to the uniforms:
    /// it's translated too, if it isn't yet.
    pub(crate) fn reach(&mut self, caller: FuncId, callee: FuncId, bound: Bound, span: &Span) {
        self.calls.push((caller, callee, span.clone()));
        if callee != self.entry && !self.reached.contains_key(&callee) {
            self.reached.insert(callee, (caller, span.clone()));
        }
        let key = (callee, bound);
        if self.queued.insert(key.clone()) {
            self.queue.push(key);
        }
    }

    /// The calls from the shader to `func`, from the shader in.
    fn calls_to(&self, mut func: FuncId) -> Vec<(String, Span)> {
        let mut calls = Vec::new();
        while let Some((caller, span)) = self.reached.get(&func) {
            calls.push((short_fn(&self.mir.funcs[func].name), span.clone()));
            func = *caller;
        }
        calls.reverse();
        calls
    }

    /// `problem`, in `func`.
    pub(crate) fn fail(&mut self, func: FuncId, problem: Problem) {
        self.errors.push(ShaderError {
            shader: short_fn(&self.mir.funcs[self.entry].name),
            message: problem.message,
            span: problem.span,
            label: problem.label,
            notes: problem.notes,
            calls: self.calls_to(func),
        });
    }

    /// WGSL can't call a function from itself, even through others.
    fn recursion(&mut self) {
        let mut callees: HashMap<FuncId, Vec<(FuncId, Span)>> = HashMap::new();
        for (caller, callee, span) in &self.calls {
            callees
                .entry(*caller)
                .or_default()
                .push((*callee, span.clone()));
        }
        // Depth first, from the shader: a call to a function still being walked is a cycle.
        let mut walking = vec![self.entry];
        let mut done = HashSet::new();
        let mut found = None;
        fn walk(
            func: FuncId,
            callees: &HashMap<FuncId, Vec<(FuncId, Span)>>,
            walking: &mut Vec<FuncId>,
            done: &mut HashSet<FuncId>,
            found: &mut Option<(FuncId, FuncId, Span)>,
        ) {
            for (callee, span) in callees.get(&func).into_iter().flatten() {
                if found.is_some() {
                    return;
                }
                if walking.contains(callee) {
                    *found = Some((func, *callee, span.clone()));
                    return;
                }
                if done.insert(*callee) {
                    walking.push(*callee);
                    walk(*callee, callees, walking, done, found);
                    walking.pop();
                }
            }
        }
        walk(self.entry, &callees, &mut walking, &mut done, &mut found);
        if let Some((caller, callee, span)) = found {
            let name = short_fn(&self.mir.funcs[callee].name);
            self.fail(
                caller,
                Problem {
                    message: msg!["a shader can't call ", code(&name), " from inside itself"],
                    span,
                    label: msg![code(format!("{name}(…)")), " is called again here"],
                    notes: reason("the GPU has no stack for recursion").advice("write it as a loop"),
                },
            );
        }
    }
}
