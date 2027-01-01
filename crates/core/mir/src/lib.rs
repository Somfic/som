//! Each function as a control-flow graph. Operands say whether they copy or move, so
//! ownership is explicit; generic functions are monomorphized, so types are concrete.

pub mod builtins;
pub mod dataflow;
mod display;
mod layout;
mod validate;

pub use layout::{Layout, kept_in_any, layout};
pub use som_ast::{BinOp, Overflow};
pub use som_resolve::DefId;
pub use som_typeck::{FloatTy, IntTy, Ty, TypeId, TypeTable, Value};

pub use som_base::{Arena, Id};
use som_base::{IdPrefix, Span};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

/// What an instance of one of `mem`'s functions about a type tells.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    SizeOf,
    AlignOf,
    TypeId,
    TypeName,
}

/// What the name of every C function `som::parallel` and `som::task` run on starts with: a program that
/// has any of them is threaded, as one that only drops tasks calls them too.
pub const THREADS: &str = "som_threads_";
/// The C function `som::parallel` runs its loops with, on every core.
pub const RUN_LOOP: &str = "som_threads_run";

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Mir {
    pub types: TypeTable,
    pub funcs: Arena<Function>,
    pub structs: Vec<StructDef>,
    /// The types implementing `Drop` themselves: what's in them can't be moved out.
    pub drop_types: HashSet<TypeId>,
    /// Called by `panic` and `@impossible`: says what failed and where, then stops.
    pub fail: Option<FuncId>,
    /// The same, called when a plain `+`, `-` or `*` goes past an end of its type.
    pub overflowed: Option<FuncId>,
    /// Every `@const` initializer and `@assert(…);`, run while compiling whether used or not.
    pub checks: Vec<FuncId>,
    /// What `som test` starts at instead of `main`: each `@test`, then a summary. Nothing
    /// else calls it, so it's shaken out of the program otherwise.
    pub tests: Option<FuncId>,
    /// The shaders `shader::vertex(f)`, `shader::fragment(f)` and `shader::compute(f)` ask for, each
    /// with what the request says it is. They're ordinary functions otherwise.
    pub stages: HashMap<FuncId, som_lang::Stage>,
    /// A shader asked for as one of a `shader::Shaders`, and that `Shaders`: its uniforms are both
    /// closures' captures, the vertex shader's first.
    pub paired: HashMap<FuncId, TypeId>,
    /// Each instance of the standard library's `vertex`, `fragment` and `compute`, which only
    /// work while compiling, and the shader it's for: `None` if what it's given isn't a
    /// function named where it's passed, or a closure.
    pub wgsl: HashMap<FuncId, Option<FuncId>>,
    /// Built to have its shaders swapped while it runs (`som run --hot`): of `wgsl`, each
    /// instance's shader by the name it's swapped by. It gives what's swapped in, if anything
    /// has been, and its own source otherwise.
    pub hot: HashMap<FuncId, String>,
    /// Each instance of `mem::size_of`, `align_of`, `type_id` and `type_name`, and the type it
    /// is about: given its body by the compile-time pass, which lays types out as C does.
    pub measures: HashMap<FuncId, (Measure, TypeId)>,
    /// The copies of functions compiled for the GPU, and WGSL's own functions: only shaders
    /// use them, never the program on the CPU.
    pub gpu: HashSet<FuncId>,
    /// What a `@draft` checks as it runs, in what a shader runs, which can't: where, and what has to
    /// be proven.
    pub unchecked_on_gpu: Vec<(Span, String)>,
    /// Of `gpu`, the copies for a GPU with ray queries: their `@if GPU_SUPPORTS_RAY_QUERIES`s
    /// take the first branch. Made only for what `shader::fragment_with_ray_queries` and
    /// `shader::compute_with_ray_queries` ask for.
    pub ray_queries: HashSet<FuncId>,
    /// The implementations of `Iterator::next`: called each time round a loop, so a C file
    /// that calls one gets a copy of it to inline, however long it is.
    pub steps: HashSet<FuncId>,
    /// The structs the language gives meaning to, by which they are.
    pub lang_structs: HashMap<DefId, som_lang::LangStruct>,
    /// For `fn main() -> !`: what turns what it gives into the program's exit code, saying
    /// why it failed if it did.
    pub main_exit: Option<FuncId>,
    /// Each `@const` the compile-time pass worked out, by its initializer, and its value: the
    /// value is all that's left where it's used, and shaders declare it once by its name.
    pub consts: Vec<(FuncId, ConstKind)>,
    /// How many bytes a pointer, a `usize` and an `isize` take on the system the program is
    /// compiled for: 4 on WebAssembly, 8 elsewhere. The compiler's own system's until the
    /// driver says.
    pub pointer_bytes: usize,
    /// The structs `any`s are.
    pub anys: HashSet<TypeId>,
    /// Each type made an `any`, by the number an `any` holds to say it's that type: its `type_id`.
    pub any_types: HashMap<u64, TypeId>,
    /// The types made each `any`, by the struct it is: what one may hold.
    pub any_holds: HashMap<TypeId, BTreeSet<TypeId>>,
    /// Of each type of a shader's uniforms, those `each_uniform` can't give the host, with no
    /// `From<&T> for Uniform`: by name, `width`, or `camera.pos`, and type. The shader says so.
    pub unset_uniforms: HashMap<TypeId, Vec<(String, TypeId)>>,
    /// Whether more than one thread may run its code, as it has one of the [`THREADS`] functions:
    /// owners are then counted atomically while they do (`Intrinsic::Retain`).
    pub threaded: bool,
    /// Built with `--profile`: shaders count the calls and loops they run too.
    pub profiling: bool,
    /// `--profile=<pattern>`: only the functions whose name holds it, whatever its case, are
    /// timed, and only the shaders whose entry's does count their loops (see [`Mir::profiled`]).
    pub profile_only: Option<String>,
    /// The functions of a base ([`Mir::after`]) that are compiled already: a program after it
    /// calls them and doesn't write them out again.
    pub compiled: Arc<HashSet<FuncId>>,
    /// Those of a base the program runs that aren't, as nothing did when the base was compiled:
    /// they're compiled with the program.
    pub also: HashSet<FuncId>,
    /// The initializers in a generic function's instances: which instance, `size<9>`.
    pub inits_in: HashMap<FuncId, FuncId>,
    struct_index: HashMap<(DefId, Vec<TypeId>), usize>,
}

impl Mir {
    /// Whether the function called `name` is profiled: built with `--profile`, and its name holds
    /// the pattern given, whatever its case, if one is.
    pub fn profiled(&self, name: &str) -> bool {
        self.profiling
            && (self.profile_only.as_deref())
                .is_none_or(|p| name.to_lowercase().contains(&p.to_lowercase()))
    }

    pub fn new(types: TypeTable) -> Self {
        Mir {
            types,
            funcs: Arena::new(),
            structs: Vec::new(),
            drop_types: HashSet::new(),
            fail: None,
            overflowed: None,
            unchecked_on_gpu: Vec::new(),
            checks: Vec::new(),
            tests: None,
            stages: HashMap::new(),
            paired: HashMap::new(),
            wgsl: HashMap::new(),
            hot: HashMap::new(),
            measures: HashMap::new(),
            lang_structs: HashMap::new(),
            gpu: HashSet::new(),
            ray_queries: HashSet::new(),
            steps: HashSet::new(),
            main_exit: None,
            consts: Vec::new(),
            pointer_bytes: std::mem::size_of::<usize>(),
            anys: HashSet::new(),
            any_types: HashMap::new(),
            any_holds: HashMap::new(),
            unset_uniforms: HashMap::new(),
            threaded: false,
            profiling: false,
            profile_only: None,
            compiled: Arc::default(),
            also: HashSet::new(),
            inits_in: HashMap::new(),
            struct_index: HashMap::new(),
        }
    }

    /// A program's, with `types`, that goes on after `base`: what of its packages an earlier build
    /// of it reached, checked, worked out and compiled. The base's functions are there to be called,
    /// run while compiling and made shaders of, and are only read; the program's own are a unit
    /// after them. What the program asks for once (its checks, its shaders) is its own.
    pub fn after(base: &Mir, types: TypeTable) -> Self {
        Mir {
            funcs: base.funcs.following(),
            structs: base.structs.clone(),
            drop_types: base.drop_types.clone(),
            fail: base.fail,
            overflowed: base.overflowed,
            threaded: base.threaded,
            paired: base.paired.clone(),
            hot: base.hot.clone(),
            gpu: base.gpu.clone(),
            ray_queries: base.ray_queries.clone(),
            steps: base.steps.clone(),
            lang_structs: base.lang_structs.clone(),
            consts: base.consts.clone(),
            pointer_bytes: base.pointer_bytes,
            anys: base.anys.clone(),
            any_types: base.any_types.clone(),
            any_holds: base.any_holds.clone(),
            unset_uniforms: base.unset_uniforms.clone(),
            compiled: base.compiled.clone(),
            struct_index: base.struct_index.clone(),
            ..Mir::new(types)
        }
    }

    /// One with nothing but the structs of `other`, whose types `types` begins with: they're made
    /// already.
    pub fn with_structs(other: &Mir, types: TypeTable) -> Self {
        Mir {
            structs: other.structs.clone(),
            struct_index: other.struct_index.clone(),
            drop_types: other.drop_types.clone(),
            anys: other.anys.clone(),
            ..Mir::new(types)
        }
    }

    pub fn add_struct(&mut self, def: StructDef) {
        let key = (def.def, def.args.clone());
        self.struct_index.insert(key, self.structs.len());
        self.structs.push(def);
    }

    pub fn has_struct(&self, def: DefId, args: &[TypeId]) -> bool {
        self.struct_index.contains_key(&(def, args.to_vec()))
    }

    pub fn retain_structs(&mut self, keep: impl Fn(&StructDef) -> bool) {
        self.structs.retain(keep);
        self.struct_index = self
            .structs
            .iter()
            .enumerate()
            .map(|(i, s)| ((s.def, s.args.clone()), i))
            .collect();
    }

    pub fn struct_def(&self, def: DefId, args: &[TypeId]) -> &StructDef {
        let Some(&index) = self.struct_index.get(&(def, args.to_vec())) else {
            let args: Vec<String> = args
                .iter()
                .map(|&a| format!("{:?}", self.types.get(a)))
                .collect();
            panic!(
                "no copy of struct {def:?} for type arguments [{}]",
                args.join(", ")
            );
        };
        &self.structs[index]
    }

    pub fn struct_def_mut(&mut self, def: DefId, args: &[TypeId]) -> &mut StructDef {
        let index = self.struct_index[&(def, args.to_vec())];
        &mut self.structs[index]
    }

    pub fn project(&self, ty: TypeId, projection: Projection) -> Option<TypeId> {
        match (projection, self.types.get(ty)) {
            (Projection::Deref, Ty::Ref { to, .. } | Ty::Ptr(to)) => Some(*to),
            (Projection::Field(i), Ty::Struct(def, args)) => {
                self.struct_def(*def, args).fields.get(i).map(|&(_, ty)| ty)
            }
            (Projection::Field(0), Ty::Optional(_)) => Some(self.types.bool),
            (Projection::Field(1), Ty::Optional(inner)) => Some(*inner),
            (Projection::Index(_), Ty::Array { element, .. } | Ty::Slice(element)) => {
                Some(*element)
            }
            (Projection::Index(_), Ty::Str) => Some(self.types.u8),
            (Projection::Field(0), Ty::PtrSlice(element)) => self.types.lookup(&Ty::Ptr(*element)),
            (Projection::Field(1), Ty::PtrSlice(_)) => Some(self.types.usize),
            (Projection::Field(0), Ty::Ref { to, .. })
                if matches!(self.types.get(*to), Ty::Slice(_) | Ty::Str) =>
            {
                Some(self.types.pointer)
            }
            (Projection::Field(1), Ty::Ref { to, .. })
                if matches!(self.types.get(*to), Ty::Slice(_) | Ty::Str) =>
            {
                self.types.lookup(&Ty::Int(IntTy::USize))
            }
            _ => None,
        }
    }

    pub fn place_ty(&self, locals: &Arena<LocalDecl>, place: &Place) -> TypeId {
        (place.projection.iter()).fold(locals[place.local].ty, |ty, &projection| {
            (self.project(ty, projection)).expect("validated MIR has well-typed places")
        })
    }

    pub fn operand_ty(&self, locals: &Arena<LocalDecl>, operand: &Operand) -> TypeId {
        match operand {
            Operand::Const(c) => c.ty,
            Operand::Copy(place) | Operand::Move(place) => self.place_ty(locals, place),
        }
    }

    pub fn func(&self, id: FuncId) -> &Function {
        &self.funcs[id]
    }

    /// A `&mut` moves: two copies of it would be two ways to change the same thing.
    pub fn is_copy(&self, ty: TypeId) -> bool {
        match self.types.get(ty) {
            Ty::Struct(def, args) => self.struct_def(*def, args).copy,
            Ty::Ref { mutable: true, .. } => false,
            Ty::Optional(inner) | Ty::Array { element: inner, .. } => self.is_copy(*inner),
            _ => true,
        }
    }
}

/// The name of an enum's first field, saying which variant it is.
pub const ENUM_TAG: &str = "tag";

/// Ids stay the same when other functions are removed.
pub type FuncId = Id<Function>;

pub type BlockId = Id<Block>;

pub type Local = Id<LocalDecl>;

pub const RETURN: Local = Id::new(0);

impl IdPrefix for Block {
    const PREFIX: &'static str = "bb";
}

impl IdPrefix for LocalDecl {
    const PREFIX: &'static str = "_";
}

/// A struct, or one copy of a generic struct per set of type arguments.
#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct StructDef {
    pub def: DefId,
    pub args: Vec<TypeId>,
    pub name: String,
    /// An enum's are its `u32` `tag`, then its common fields, then each variant's own fields
    /// (named like `Circle.0`, `Rect.w`), of which only the tag's variant's hold anything.
    pub fields: Vec<(String, TypeId)>,
    pub variants: Option<Vec<VariantDef>>,
    pub copy: bool,
    /// An `extern struct`: values are pointers to a struct only C sees inside.
    pub handle: bool,
}

impl StructDef {
    pub fn variant_fields(&self, variant: usize) -> &[usize] {
        &self.variants.as_ref().expect("only enums have variants")[variant].fields
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct VariantDef {
    pub name: String,
    /// Indexes into the enum's `fields`: the common ones, then its own.
    pub fields: Vec<usize>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Function {
    pub name: String,
    pub params: Vec<TypeId>,
    pub ret: TypeId,
    pub span: Span,
    /// `None` for extern declarations.
    pub body: Option<Body>,
    pub link_name: Option<String>,
    /// An extern's type as C declares it, `@c_type`: its prototype, and what each argument
    /// and its result are cast to and from.
    pub c_type: Option<String>,
    /// `@weak`: an extern the program links without, whose address is then null.
    pub weak: bool,
    pub library: Option<PathBuf>,
    pub is_entry: bool,
    pub variadic: bool,
    /// `prop len: usize`, read as `list.len`: in a shader, not counted as a call with `--profile`.
    pub prop: bool,
    /// Which of the standard library's functions that the compiler makes it's an instance of.
    pub builtin: Option<som_lang::BuiltinFunc>,
}

impl Function {
    /// What a call of it is in a shader, if the GPU has something in its place.
    pub fn gpu(&self) -> Option<builtins::Gpu> {
        match builtins::implementation(self.builtin?) {
            builtins::Implementation::Gpu(gpu) => Some(gpu),
            _ => None,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Body {
    pub locals: Arena<LocalDecl>,
    pub arg_count: usize,
    /// Pointers the function must assign through on every path before it returns, and
    /// before reading through them.
    pub outs: Vec<Local>,
    /// Temporaries holding a method call's `&mut` of its receiver: until the call uses it,
    /// it's only a shared borrow, so `v.push(v.len())` can still read `v`.
    pub two_phase: Vec<Local>,
    /// Each `any` a value is moved into, after the temporary of the write that does: it goes
    /// through a raw pointer, which doesn't say where to.
    pub moved_into: Vec<(Local, Local)>,
    /// The entry block is `bb0`.
    pub blocks: Arena<Block>,
}

impl Body {
    /// Every type it names, `ty`'s, and every function, `func`'s, made what they say: for
    /// moving it from one program's tables to another's.
    pub fn map_ids(
        &mut self,
        ty: &mut impl FnMut(TypeId) -> TypeId,
        func: &mut impl FnMut(FuncId) -> FuncId,
    ) {
        fn constant(
            c: &mut Const,
            ty: &mut impl FnMut(TypeId) -> TypeId,
            func: &mut impl FnMut(FuncId) -> FuncId,
        ) {
            c.ty = ty(c.ty);
            match &mut c.kind {
                ConstKind::Func(f) | ConstKind::Pending(f) => *f = func(*f),
                ConstKind::Aggregate(items) => {
                    for item in items {
                        constant(item, ty, func);
                    }
                }
                _ => {}
            }
        }
        fn operand(
            o: &mut Operand,
            ty: &mut impl FnMut(TypeId) -> TypeId,
            func: &mut impl FnMut(FuncId) -> FuncId,
        ) {
            if let Operand::Const(c) = o {
                constant(c, ty, func);
            }
        }
        for local in self.locals.iter_mut() {
            local.ty = ty(local.ty);
        }
        for block in self.blocks.iter_mut() {
            for statement in &mut block.stmts {
                match &mut statement.kind {
                    StatementKind::Assign(_, rvalue) => {
                        match rvalue {
                            Rvalue::Array { ty: t, .. }
                            | Rvalue::Repeat { ty: t, .. }
                            | Rvalue::MakeSlice { ty: t, .. }
                            | Rvalue::Cast { ty: t, .. }
                            | Rvalue::Struct { ty: t, .. }
                            | Rvalue::Intrinsic { ty: t, .. } => *t = ty(*t),
                            Rvalue::Call { func: f, .. } => *f = func(*f),
                            _ => {}
                        }
                        for o in rvalue.operands_mut() {
                            operand(o, ty, func);
                        }
                    }
                    StatementKind::Drop { glue, .. } => *glue = func(*glue),
                    StatementKind::StorageLive(_) | StatementKind::StorageDead(_) => {}
                }
            }
            if let TerminatorKind::Branch { condition, .. } = &mut block.terminator.kind {
                operand(condition, ty, func);
            }
        }
    }

    pub fn operands(&self) -> Vec<&Operand> {
        let mut found = Vec::new();
        for block in self.blocks.iter() {
            for statement in &block.stmts {
                if let StatementKind::Assign(_, rvalue) = &statement.kind {
                    found.extend(rvalue.operands());
                }
            }
            if let TerminatorKind::Branch { condition, .. } = &block.terminator.kind {
                found.push(condition);
            }
        }
        found
    }

    pub fn operands_mut(&mut self) -> Vec<&mut Operand> {
        let mut found = Vec::new();
        for block in self.blocks.iter_mut() {
            for statement in &mut block.stmts {
                if let StatementKind::Assign(_, rvalue) = &mut statement.kind {
                    found.extend(rvalue.operands_mut());
                }
            }
            if let TerminatorKind::Branch { condition, .. } = &mut block.terminator.kind {
                found.push(condition);
            }
        }
        found
    }

    pub fn local(&self, local: Local) -> &LocalDecl {
        &self.locals[local]
    }

    pub fn block(&self, block: BlockId) -> &Block {
        &self.blocks[block]
    }

    pub fn args(&self) -> impl Iterator<Item = Local> {
        (1..=self.arg_count).map(Id::new)
    }

    /// `a` is `b`, and `b` is `a`: their declarations, and everywhere they're mentioned.
    pub fn swap_locals(&mut self, a: Local, b: Local) {
        let swap = |local: &mut Local| {
            if *local == a {
                *local = b;
            } else if *local == b {
                *local = a;
            }
        };
        let place = |place: &mut Place| {
            swap(&mut place.local);
            for projection in &mut place.projection {
                if let Projection::Index(index) = projection {
                    swap(index);
                }
            }
        };
        for block in self.blocks.iter_mut() {
            for statement in &mut block.stmts {
                for (read, _) in &mut statement.reads {
                    place(read);
                }
                match &mut statement.kind {
                    StatementKind::Assign(to, rvalue) => {
                        place(to);
                        if let Rvalue::Ref {
                            place: borrowed, ..
                        } = rvalue
                        {
                            place(borrowed);
                        }
                        for operand in rvalue.operands_mut() {
                            if let Operand::Copy(p) | Operand::Move(p) = operand {
                                place(p);
                            }
                        }
                    }
                    StatementKind::StorageLive(local) | StatementKind::StorageDead(local) => {
                        swap(local)
                    }
                    StatementKind::Drop {
                        place: dropped,
                        flag,
                        ..
                    } => {
                        place(dropped);
                        if let Some(flag) = flag {
                            swap(flag);
                        }
                    }
                }
            }
            if let TerminatorKind::Branch {
                condition: Operand::Copy(p) | Operand::Move(p),
                ..
            } = &mut block.terminator.kind
            {
                place(p);
            }
        }
        self.two_phase.iter_mut().for_each(swap);
        for (write, any) in &mut self.moved_into {
            swap(write);
            swap(any);
        }
        self.outs.iter_mut().for_each(swap);
        self.locals.swap(a, b);
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct LocalDecl {
    pub ty: TypeId,
    /// Temporaries have none.
    pub name: Option<String>,
    pub mutable: bool,
    pub span: Span,
    /// Holds the one constant it's assigned for as long as the program runs, so what's lent of it never dangles:
    /// the `5` of `&5`.
    pub fixed: bool,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Block {
    pub stmts: Vec<Statement>,
    pub terminator: Terminator,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
    /// Where each place among its operands is read, in operand order, so diagnostics can
    /// point at `p.age` in `f(p.age)` rather than the whole statement.
    pub reads: Vec<(Place, Span)>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum StatementKind {
    Assign(Place, Rvalue),
    StorageLive(Local),
    StorageDead(Local),
    /// Calls `glue` with a reference to `place`. With `flag`, only if that local is `true`:
    /// the value was moved on some paths here and not on others.
    Drop {
        place: Place,
        glue: FuncId,
        flag: Option<Local>,
    },
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct Terminator {
    pub kind: TerminatorKind,
    pub span: Span,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum TerminatorKind {
    Goto(BlockId),
    Branch {
        condition: Operand,
        then: BlockId,
        otherwise: BlockId,
    },
    Return,
    Unreachable,
}

impl TerminatorKind {
    pub fn successors(&self) -> Vec<BlockId> {
        match self {
            TerminatorKind::Goto(b) => vec![*b],
            TerminatorKind::Branch {
                then, otherwise, ..
            } => vec![*then, *otherwise],
            TerminatorKind::Return | TerminatorKind::Unreachable => Vec::new(),
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Place {
    pub local: Local,
    pub projection: Vec<Projection>,
}

impl Place {
    pub fn local(local: Local) -> Place {
        Place {
            local,
            projection: Vec::new(),
        }
    }

    pub fn project(mut self, projection: Projection) -> Place {
        self.projection.push(projection);
        self
    }

    /// Its own local, then those holding indexes.
    pub fn locals(&self) -> impl Iterator<Item = Local> + '_ {
        std::iter::once(self.local).chain(self.projection.iter().filter_map(|p| match p {
            Projection::Index(index) => Some(*index),
            _ => None,
        }))
    }

    pub fn index_locals(&self) -> impl Iterator<Item = Local> + '_ {
        self.locals().skip(1)
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Projection {
    /// An optional's `.0` is whether it holds a value and `.1` the value; a slice
    /// reference's `.0` is where its elements start and `.1` how many there are.
    Field(usize),
    Deref,
    /// The index, a `usize`, has already been checked to be in bounds.
    Index(Local),
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum Rvalue {
    Use(Operand),
    Ref {
        mutable: bool,
        place: Place,
    },
    Binary {
        op: BinOp,
        lhs: Operand,
        rhs: Operand,
    },
    Not(Operand),
    /// Whether `lhs op rhs`, of integers, goes past an end of their type: a plain `+`, `-`
    /// or `*` is checked with it before it's worked out, and the program fails if it does.
    Overflows {
        op: BinOp,
        lhs: Operand,
        rhs: Operand,
    },
    /// An optional without a value is `Zeroed`.
    Some(Operand),
    Array {
        ty: TypeId,
        items: Vec<Operand>,
    },
    Repeat {
        ty: TypeId,
        operand: Operand,
    },
    MakeSlice {
        ty: TypeId,
        start: Operand,
        len: Operand,
    },
    /// An integer wraps if it doesn't fit; a float becomes the integer nearest zero,
    /// saturating. Also turns a reference to an array or `[mut T]` into a slice.
    Cast {
        operand: Operand,
        ty: TypeId,
    },
    /// With `variant`, an enum with that variant's fields and its tag set.
    Struct {
        ty: TypeId,
        variant: Option<usize>,
        fields: Vec<Operand>,
    },
    Call {
        func: FuncId,
        args: Vec<Operand>,
    },
    /// Through a function's address, a `fn(…) -> …`: `ops[0](5)`.
    CallIndirect {
        callee: Operand,
        args: Vec<Operand>,
    },
    /// Raw memory through a `*T`; nothing checks it. It's what `List` is built on.
    Intrinsic {
        intrinsic: Intrinsic,
        args: Vec<Operand>,
        ty: TypeId,
    },
}

impl Rvalue {
    /// Whether it calls a function, named or through its address.
    pub fn is_call(&self) -> bool {
        matches!(self, Rvalue::Call { .. } | Rvalue::CallIndirect { .. })
    }

    pub fn operands(&self) -> Vec<&Operand> {
        match self {
            Rvalue::Use(op)
            | Rvalue::Not(op)
            | Rvalue::Some(op)
            | Rvalue::Repeat { operand: op, .. }
            | Rvalue::Cast { operand: op, .. } => vec![op],
            Rvalue::Binary { lhs, rhs, .. }
            | Rvalue::Overflows { lhs, rhs, .. }
            | Rvalue::MakeSlice {
                start: lhs,
                len: rhs,
                ..
            } => vec![lhs, rhs],
            Rvalue::Struct { fields: ops, .. }
            | Rvalue::Array { items: ops, .. }
            | Rvalue::Call { args: ops, .. }
            | Rvalue::Intrinsic { args: ops, .. } => ops.iter().collect(),
            Rvalue::CallIndirect { callee, args } => std::iter::once(callee).chain(args).collect(),
            Rvalue::Ref { .. } => Vec::new(),
        }
    }

    pub fn operands_mut(&mut self) -> Vec<&mut Operand> {
        match self {
            Rvalue::Use(op)
            | Rvalue::Not(op)
            | Rvalue::Some(op)
            | Rvalue::Repeat { operand: op, .. }
            | Rvalue::Cast { operand: op, .. } => vec![op],
            Rvalue::Binary { lhs, rhs, .. }
            | Rvalue::Overflows { lhs, rhs, .. }
            | Rvalue::MakeSlice {
                start: lhs,
                len: rhs,
                ..
            } => vec![lhs, rhs],
            Rvalue::Struct { fields: ops, .. }
            | Rvalue::Array { items: ops, .. }
            | Rvalue::Call { args: ops, .. }
            | Rvalue::Intrinsic { args: ops, .. } => ops.iter_mut().collect(),
            Rvalue::CallIndirect { callee, args } => {
                std::iter::once(callee).chain(args.iter_mut()).collect()
            }
            Rvalue::Ref { .. } => Vec::new(),
        }
    }

    pub fn places(&self) -> Vec<&Place> {
        match self {
            Rvalue::Ref { place, .. } => vec![place],
            _ => self
                .operands()
                .into_iter()
                .filter_map(Operand::place)
                .collect(),
        }
    }

    pub fn moves(&self) -> Vec<&Place> {
        (self.operands().into_iter())
            .filter_map(|op| match op {
                Operand::Move(place) => Some(place),
                _ => None,
            })
            .collect()
    }
}

/// What an `Rvalue::Intrinsic` does, given its arguments: a pointer `p` to `T`s, then the rest.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intrinsic {
    /// `p, count`: room for `count` `T`s, moved from where `p` points (or new, if it's null).
    Resize,
    /// `p`: gives back what `p` points to.
    Free,
    /// `p`: the `T` there, moved or copied out.
    Take,
    /// `p, value`: stores `value` there, without reading what was there.
    Put,
    /// `p`, as a reference to the `T` there.
    At,
    /// `p, len`: a slice of the `len` `T`s starting at `p`.
    View,
    /// `p`: whether it's null.
    IsNull,
    /// `p`, to a count of owners: how many, seeing all that those who let go did.
    Owners,
    /// `p`, to a count of owners: one more. A count of `usize::MAX`, a literal's, stays.
    Retain,
    /// `p`, to a count of owners: one fewer, and whether that was the last.
    Release,
}

impl Intrinsic {
    /// Changes memory, or reads what another thread may, so it has to happen where it's
    /// written, even if its result isn't used.
    pub fn has_effect(self) -> bool {
        matches!(
            self,
            Intrinsic::Resize
                | Intrinsic::Free
                | Intrinsic::Put
                | Intrinsic::Owners
                | Intrinsic::Retain
                | Intrinsic::Release
        )
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub enum Operand {
    Copy(Place),
    /// The place may not be used again until it's reassigned.
    Move(Place),
    Const(Const),
}

impl Operand {
    pub fn place(&self) -> Option<&Place> {
        match self {
            Operand::Copy(place) | Operand::Move(place) => Some(place),
            Operand::Const(_) => None,
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq)]
pub struct Const {
    pub kind: ConstKind,
    pub ty: TypeId,
}

#[derive(serde::Serialize, serde::Deserialize, Clone, PartialEq)]
pub enum ConstKind {
    Int(i128),
    Float(f64),
    Bool(bool),
    Str(String),
    /// Text that isn't UTF-8, worked out while compiling: a file's bytes, kept as they are.
    Bytes(Vec<u8>),
    Unit,
    Func(FuncId),
    /// Every byte zero: `0`, `false`, a null pointer, or a struct of those.
    Zeroed,
    /// A struct, enum, array, optional or range: its parts in the order `Projection`s reach
    /// them.
    Aggregate(Vec<Const>),
    /// A `@const`'s initializer, which `som_comptime` runs and replaces with its value.
    Pending(FuncId),
}

impl ConstKind {
    /// As a value of type `ty`: a whole number of a float type is that float, `640` as an
    /// `f32` is `640.0`, which the type checker found exact.
    pub fn as_number_of(self, types: &TypeTable, ty: TypeId) -> ConstKind {
        match (self, types.get(ty)) {
            (ConstKind::Int(n), Ty::Float(_)) => ConstKind::Float(n as f64),
            (kind, _) => kind,
        }
    }
}
