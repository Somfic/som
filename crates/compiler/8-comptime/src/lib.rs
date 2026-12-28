//! Works out each `@const` whose value runs code, by running its initializer while compiling,
//! then puts the value it gets in the program in place of every `ConstKind::Pending`.
//!
//! Runs after the borrow checker, so the code it runs has passed every check. It's a small
//! interpreter over MIR: each function call a frame of locals, each value a [`Value`]. It
//! does what the program would do when it runs: integers wrap to their type's width, `f32`
//! rounds to `f32` at every step, and `usize` is the host's width, like the C backend's.
//! Memory it allocates is bytes, laid out as C lays them out (see [`memory`]), and the C
//! functions the standard library's text uses (`memcpy`, `strlen`, `snprintf`, …) are done
//! here, in Rust (see [`natives`]). Other extern functions are called for real (see
//! [`foreign`]).

mod error;
mod foreign;
mod limits;
mod machine;
mod memory;
mod natives;
mod numbers;
mod printf;
mod suggest;
mod uses;

pub use error::{ComptimeError, Level, Said, Step, Working};
pub use foreign::{opened, opened_since, times_opened};
pub use limits::STEP_LIMIT;
pub use memory::struct_layouts;
pub use natives::hide_printing;
pub use suggest::{CouldBeConst, could_be_const};
pub use uses::of_program;

use machine::Machine;
use som_base::Span;
use som_lang::Builtin;
use som_mir::*;
use std::collections::HashMap;

/// Works out initializers `inits`: each one's value, or why it can't be worked out. For a
/// constant needed before the program's types can be checked: `mir` need only have what
/// they run.
pub fn evaluate(mir: &Mir, inits: &[FuncId]) -> (Vec<Option<ConstKind>>, Vec<ComptimeError>) {
    let mut state = State::new(mir);
    let values = inits.iter().map(|&init| state.init(init).ok()).collect();
    (values, deduplicated(state.errors))
}

/// What an `@for` goes through, given by initializer `init`: an array's or a `List`'s values,
/// each with its type. `Ok(None)` if it gives neither.
pub fn list(mir: &Mir, init: FuncId) -> Result<Option<Vec<Const>>, Vec<ComptimeError>> {
    let mut state = State::new(mir);
    let span = mir.funcs[init].span.clone();
    state.running.push(init);
    let mut machine = Machine::new(&mut state);
    let result = machine.run(init);
    let trace = machine.trace();
    let result = result.and_then(|value| machine.items(&value, mir.funcs[init].ret, &span));
    if result.is_ok() && !machine.state.errors.is_empty() {
        return Err(deduplicated(state.errors));
    }
    match result {
        Ok(None) => Ok(None),
        Ok(Some((element, values))) => {
            let baked: Result<Vec<Const>, _> = (values.iter())
                .map(|v| Ok(Const { kind: machine.bake(v, element)?, ty: element }))
                .collect();
            baked.map(Some).map_err(|(what, _): machine::Unkeepable| {
                vec![ComptimeError::ConstHoldsMemory {
                    name: const_name(mir, init),
                    part: None,
                    what,
                    span,
                }]
            })
        }
        Err(Stop::Report(fault, at)) => {
            let at = machine.blame(at);
            let trace = trace[machine.std_frames().min(trace.len())..].to_vec();
            Err(vec![fault.into_error(at, trace)])
        }
        Err(Stop::Quiet) => Err(deduplicated(state.errors)),
    }
}

/// What calling `func` with `args` gives while compiling, for a call in a type written
/// `call` at `span`: `@channels(Alpha::Translucent)`. `None` if it can't be worked out, and
/// why. `mir` need only have what it runs.
pub fn call(
    mir: &Mir,
    func: FuncId,
    args: &[Const],
    call: &str,
    span: &Span,
) -> (Option<ConstKind>, Vec<ComptimeError>) {
    let mut state = State::new(mir);
    state.origin = span.source.path().map(std::path::Path::to_path_buf);
    let value = state.call(func, args, call, span);
    (value, deduplicated(state.errors))
}

/// What `func` gives, if it's one that measures a type: `mem::size_of<T>()` gives `T`'s size, as C
/// lays it out, `align_of` its alignment, `type_id` a number for it and `type_name` its name.
fn measured(mir: &Mir, func: FuncId) -> Option<ConstKind> {
    let &(measure, ty) = mir.measures.get(&func)?;
    Some(match measure {
        Measure::SizeOf => ConstKind::Int(som_mir::layout(mir, ty)?.size as i128),
        Measure::AlignOf => ConstKind::Int(som_mir::layout(mir, ty)?.align as i128),
        Measure::TypeId => ConstKind::Int(i128::from(mir.type_id(ty))),
        Measure::TypeName => ConstKind::Str(mir.display_ty(ty)),
    })
}

/// Each function that measures a type gives what it [`measured`].
fn measures(mir: &mut Mir) {
    let measured: Vec<(FuncId, ConstKind)> =
        (mir.measures.keys()).filter_map(|&f| Some((f, measured(mir, f)?))).collect();
    for (func, kind) in measured {
        let span = mir.funcs[func].span.clone();
        let ret = mir.funcs[func].ret;
        let mut locals = Arena::new();
        locals.alloc(LocalDecl {
            ty: ret,
            name: None,
            mutable: false,
            span: span.clone(),
            fixed: false,
        });
        let params = mir.funcs[func].params.clone();
        for &ty in &params {
            locals.alloc(LocalDecl {
                ty,
                name: None,
                mutable: false,
                span: span.clone(),
                fixed: false,
            });
        }
        let value = Const { kind, ty: ret };
        let mut blocks = Arena::new();
        blocks.alloc(Block {
            stmts: vec![Statement {
                kind: StatementKind::Assign(
                    Place::local(RETURN),
                    Rvalue::Use(Operand::Const(value)),
                ),
                span: span.clone(),
                reads: Vec::new(),
            }],
            terminator: Terminator {
                kind: TerminatorKind::Return,
                span,
            },
        });
        mir.funcs[func].body = Some(Body {
            locals,
            arg_count: params.len(),
            outs: Vec::new(),
            two_phase: Vec::new(),
            moved_into: Vec::new(),
            blocks,
        });
    }
}

/// Works out every initializer the program uses, and puts their values in its place. If
/// one can't be worked out, says why, and leaves the program as it was.
/// What's in a generic function is said with where it's used, by code that's `own`, the program's, if any is.
pub fn run(mir: &mut Mir, own: &dyn Fn(&Span) -> bool) -> Ran {
    measures(mir);
    // `@const assert(…);`, each run for what it checks; then each constant something uses.
    let mut wanted = mir.checks.clone();
    for (_, func) in mir.funcs.own_with_ids() {
        if let Some(body) = &func.body {
            for op in body.operands() {
                if let Operand::Const(Const {
                    kind: ConstKind::Pending(init),
                    ..
                }) = op
                {
                    wanted.push(*init);
                }
            }
        }
    }
    let mut state = State::new(mir);
    state.uses = uses::Uses::by(own);
    for init in wanted {
        let _ = state.init(init);
    }
    let State {
        results, errors, said, ..
    } = state;
    let errors = deduplicated(errors);
    if !errors.is_empty() {
        return Ran { errors, said };
    }
    let mut consts: Vec<(FuncId, ConstKind)> = (results.iter())
        .filter_map(|(&init, value)| Some((init, value.clone()?)))
        .collect();
    consts.sort_by_key(|(init, _)| *init);
    // After a base's, which are worked out ([`Mir::after`]).
    mir.consts.extend(consts);
    for func in &mut mir.funcs {
        let Some(body) = &mut func.body else {
            continue;
        };
        for op in body.operands_mut() {
            if let Operand::Const(c) = op
                && let ConstKind::Pending(init) = c.kind
                && let Some(Some(value)) = results.get(&init)
            {
                c.kind = value.clone().as_number_of(&mir.types, c.ty);
            }
        }
    }
    Ran { errors, said }
}

/// What [`run`] finds.
pub struct Ran {
    pub errors: Vec<ComptimeError>,
    /// The warnings and hints the program or its packages have the compiler say, for [`of_program`].
    pub said: Vec<Said>,
}

/// The same error, said the same way, once: copies of an `@for` around items share where
/// they're written.
fn deduplicated(errors: Vec<ComptimeError>) -> Vec<ComptimeError> {
    let mut kept: Vec<ComptimeError> = Vec::new();
    for e in errors {
        if !kept.contains(&e) {
            kept.push(e);
        }
    }
    kept
}

struct State<'m> {
    mir: &'m Mir,
    /// Each initializer worked out: its value, or `None` if it couldn't be (and was reported).
    results: HashMap<FuncId, Option<ConstKind>>,
    /// The initializers being worked out, outermost first.
    running: Vec<FuncId>,
    errors: Vec<ComptimeError>,
    /// What it had the compiler say that isn't an error.
    said: Vec<Said>,
    /// Where generic functions are used.
    uses: uses::Uses<'m>,
    /// The file a relative path is from, when it isn't the one whose code is worked out: a
    /// call in a type, `[u8; @File::size("a.ch8")]`, is from where it's needed.
    origin: Option<std::path::PathBuf>,
}

impl<'m> State<'m> {
    fn new(mir: &'m Mir) -> State<'m> {
        State {
            mir,
            results: HashMap::new(),
            running: Vec::new(),
            errors: Vec::new(),
            said: Vec::new(),
            uses: uses::Uses::by(&|_| false),
            origin: None,
        }
    }

    /// What calling `func` with `args`, each a constant, gives while compiling, and how many
    /// steps it took: `None` if it can't be worked out within `limit` steps, or what it gives
    /// can't be put in the program.
    fn try_call(
        mir: &'m Mir,
        func: FuncId,
        args: &[Operand],
        limit: u64,
    ) -> Option<(ConstKind, u64)> {
        let mut state = State::new(mir);
        let mut machine = Machine::new(&mut state);
        let span = mir.funcs[func].span.clone();
        let values = (args.iter())
            .map(|a| machine.operand(a, &span))
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        machine.limit = limit;
        machine.memory_limit = limits::TRY_MEMORY_LIMIT;
        let value = machine.run_with(func, values).ok()?;
        let steps = machine.steps;
        let kind = machine.bake(&value, mir.funcs[func].ret).ok()?;
        Some((kind, steps))
    }

    /// The value of initializer `init`, working it out the first time.
    fn init(&mut self, init: FuncId) -> Result<ConstKind, Stop> {
        if let Some(result) = self.results.get(&init) {
            return result.clone().ok_or(Stop::Quiet);
        }
        if self.running.contains(&init) {
            return Err(Stop::Report(
                Fault::Cycle(const_name(self.mir, init)),
                self.mir.funcs[init].span.clone(),
            ));
        }
        self.running.push(init);
        let mir = self.mir;
        let mut machine = Machine::new(self);
        let result = machine.run(init);
        let trace = machine.trace();
        // Said where the program goes into the standard library, not where in it.
        let result = result.map_err(|stop| match stop {
            Stop::Report(fault, span) => Stop::Report(fault, machine.blame(span)),
            stop => stop,
        });
        let trace = trace[machine.std_frames()..].to_vec();
        // Its value, while the memory it might point to is still there.
        let result = result.map(|value| machine.bake(&value, mir.funcs[init].ret));
        self.running.pop();
        let result = match result {
            Ok(Ok(kind)) => Some(kind),
            Ok(Err((what, at))) => {
                let name = const_name(mir, init);
                self.errors.push(ComptimeError::ConstHoldsMemory {
                    part: (!at.is_empty()).then(|| format!("{name}{}", at.concat())),
                    name,
                    what,
                    span: mir.funcs[init].span.clone(),
                });
                None
            }
            Err(Stop::Report(fault, span)) => {
                let mut trace = trace;
                if let Some(&instance) = mir.inits_in.get(&init) {
                    trace.extend(self.uses.of(mir, instance));
                }
                self.errors.push(fault.into_error(span, trace));
                None
            }
            Err(Stop::Quiet) => None,
        };
        self.results.insert(init, result.clone());
        result.ok_or(Stop::Quiet)
    }
}

impl State<'_> {
    /// Like [`State::init`], for a call in a type: the outermost thing being worked out is
    /// the call, `call`, where it's written, `span`.
    fn call(&mut self, func: FuncId, args: &[Const], call: &str, span: &Span) -> Option<ConstKind> {
        let mir = self.mir;
        let mut machine = Machine::new(self);
        let result = (args.iter())
            .map(|arg| machine.constant(arg, span))
            .collect::<Result<Vec<_>, _>>()
            .and_then(|values| machine.run_with(func, values));
        let mut trace = machine.trace();
        let result = result.map_err(|stop| match stop {
            Stop::Report(fault, at) => Stop::Report(fault, machine.blame(at)),
            stop => stop,
        });
        let mut trace = trace.split_off(machine.std_frames());
        // The function itself is the call in the type.
        trace.pop();
        trace.push(Working {
            name: call.to_string(),
            span: span.clone(),
            step: Step::Constant,
        });
        let result = result.map(|value| machine.bake(&value, mir.funcs[func].ret));
        match result {
            Ok(Ok(kind)) => Some(kind),
            Ok(Err((what, _))) => {
                self.errors.push(ComptimeError::ConstHoldsMemory {
                    name: call.to_string(),
                    part: None,
                    what,
                    span: span.clone(),
                });
                None
            }
            Err(Stop::Report(fault, at)) => {
                self.errors.push(fault.into_error(at, trace));
                None
            }
            Err(Stop::Quiet) => None,
        }
    }
}

/// The name of the `@const` initializer `init` works out: `BUFFER`.
fn const_name(mir: &Mir, init: FuncId) -> String {
    let name = &mir.funcs[init].name;
    let named = (name.strip_prefix(Builtin::Const.name())).and_then(|rest| rest.strip_prefix(' '));
    named.unwrap_or(name).to_string()
}

fn is_std(name: &str) -> bool {
    (name.strip_prefix(som_lang::PRELUDE_MODULE)).is_some_and(|rest| rest.starts_with("::"))
}

fn c_name(function: &Function) -> String {
    function.link_name.clone().unwrap_or(function.name.clone())
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    /// A local before it's assigned, or after its scope ends; memory never written.
    Uninit,
    Int(i128),
    Float(f64),
    Bool(bool),
    Unit,
    Func(FuncId),
    /// A struct's, enum's, array's, optional's or range's parts, in order.
    Agg(Vec<Value>),
    /// A reference, or a pointer: where it points.
    Ref(Loc),
    Null,
    /// A reference to a slice: where its first element is (`None` for an empty one with
    /// nowhere to start), and how many there are.
    Slice {
        start: Option<Loc>,
        len: usize,
    },
    /// A local's part written as a type other than its own, as an `any` keeps a small value
    /// where a pointer would be: the bytes it was written as, and that type. Read as
    /// whatever type is asked for.
    Raw(Vec<memory::Byte>, TypeId),
}

/// Where a value is: a local, then a path through its parts; or a byte in the heap.
#[derive(Clone, Debug, PartialEq)]
struct Loc {
    root: Root,
    /// For a local, the parts on the way to it. Empty in the heap, where the offset says
    /// where it is.
    path: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
enum Root {
    Local {
        frame: usize,
        local: Local,
    },
    Heap {
        alloc: usize,
        offset: usize,
    },
    /// A real address, of memory C gave: `getenv`'s text, `fopen`'s `FILE`.
    Foreign {
        address: usize,
    },
}

impl Loc {
    fn local(frame: usize, local: Local) -> Loc {
        Loc {
            root: Root::Local { frame, local },
            path: Vec::new(),
        }
    }

    fn heap(alloc: usize, offset: usize) -> Loc {
        Loc {
            root: Root::Heap { alloc, offset },
            path: Vec::new(),
        }
    }

    fn foreign(address: usize) -> Loc {
        Loc {
            root: Root::Foreign { address },
            path: Vec::new(),
        }
    }
}

/// Why running stopped: an error to report, at this span; or quietly, for one already reported.
enum Stop {
    Report(Fault, Span),
    Quiet,
}

enum Fault {
    CallsExtern(String),
    /// An extern function that can't be called while compiling, and why.
    Foreign(String, foreign::Missing),
    Impossible,
    /// With `true`, `MIN / -1`.
    DividedByZero(bool),
    /// A plain `+`, `-` or `*` went past an end of its type: the operator, and the type.
    Overflowed(&'static str, String),
    TooLong,
    /// A call of C's that ends the program, `exit(3)`, with what it exits with.
    Exited(String, Option<i64>),
    /// Calls went deeper than `DEPTH_LIMIT`.
    TooDeep,
    /// The heap would hold more than this many bytes.
    TooMuchMemory(usize),
    Cycle(String),
    NotSupported(&'static str),
    OutOfBounds,
    Failed(String),
}

impl Fault {
    fn into_error(self, span: Span, trace: Vec<Working>) -> ComptimeError {
        match self {
            Fault::Foreign(function, missing) => ComptimeError::ConstCallsExtern {
                reason: missing.reason(),
                function,
                span,
                trace,
            },
            Fault::CallsExtern(function) => ComptimeError::ConstCallsExtern {
                reason: "an extern function only exists when the program runs".to_string(),
                function,
                span,
                trace,
            },
            Fault::Impossible => ComptimeError::ConstReachedImpossible { span, trace },
            Fault::DividedByZero(overflow) => ComptimeError::ConstDividedByZero {
                overflow,
                span,
                trace,
            },
            Fault::Overflowed(op, ty) => ComptimeError::ConstOverflowed { op, ty, span, trace },
            Fault::TooLong => ComptimeError::ConstTooLong { span, trace },
            Fault::TooDeep => ComptimeError::ConstTooDeep { span, trace },
            Fault::Exited(function, code) => ComptimeError::ConstExited {
                function,
                code,
                span,
                trace,
            },
            Fault::TooMuchMemory(limit) => ComptimeError::ConstTooMuchMemory { limit, span, trace },
            Fault::Cycle(name) => ComptimeError::ConstCycle { name, span, trace },
            Fault::NotSupported(what) => ComptimeError::ConstNotSupported { what, span, trace },
            Fault::OutOfBounds => ComptimeError::ConstOutOfBounds { span, trace },
            Fault::Failed(message) => ComptimeError::ConstFailed {
                message,
                span,
                trace,
                at: None,
            },
        }
    }
}

fn unsupported<T>(what: &'static str, span: &Span) -> Result<T, Stop> {
    Err(Stop::Report(Fault::NotSupported(what), span.clone()))
}

fn out_of_bounds<T>(span: &Span) -> Result<T, Stop> {
    Err(Stop::Report(Fault::OutOfBounds, span.clone()))
}

/// Where pointer `value` points: `None` for null. A pointer never set is null: that's what
/// `som::mem::null` gives.
fn pointer(value: &Value, span: &Span) -> Result<Option<Loc>, Stop> {
    match value {
        Value::Ref(loc) => Ok(Some(loc.clone())),
        Value::Null | Value::Uninit => Ok(None),
        _ => unsupported("this kind of pointer", span),
    }
}

fn count(value: &Value, span: &Span) -> Result<usize, Stop> {
    match value {
        Value::Int(n) => usize::try_from(*n).or_else(|_| out_of_bounds(span)),
        _ => unsupported("a count that isn't a number", span),
    }
}
