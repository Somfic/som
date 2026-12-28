//! `--stack`: which calls are going on, for `meta::stack` and what a failure prints. Each function that
//! calls something has a frame, a local of its C function, linked to its caller's while it runs, and
//! writes where each call is in it before making it. A thread has its own.
//!
//! It takes no help from the system, so it's the same on each, the web too, and what the C
//! compiler inlines is still there. What it costs is time, up to about twice as much in code that's
//! mostly calls, so nothing of it is emitted without `--stack`.

use crate::Emitter;
use crate::runtime::c_string;
use som_base::Span;
use som_mir::{Body, Function, Mir, Rvalue, StatementKind};

const RUNTIME: &str = include_str!("stack.c");

/// What `meta::stack` asks in a program built without `--stack`: there are no frames.
const NONE: &str = "void* som_stack_up(void* frame) { (void)frame; return 0; }
uint8_t* som_stack_file(void* frame) { (void)frame; return 0; }
uint8_t* som_stack_function(void* frame) { (void)frame; return 0; }
uint32_t som_stack_line(void* frame) { (void)frame; return 0; }
uint32_t som_stack_column(void* frame) { (void)frame; return 0; }
";

/// Gives a frame's caller, or for none the innermost frame.
const UP: &str = "som_stack_up";

/// A function's own frame.
const FRAME: &str = "som_frame";

/// The runtime: the frames', with `--stack`, or if `mir` asks for them, what says there are none.
pub(crate) fn runtime(mir: &Mir, stack: bool) -> String {
    match stack {
        true if mir.threaded => format!("#define SOM_STACK_THREADS\n{RUNTIME}"),
        true => RUNTIME.to_string(),
        false if mir.funcs.iter().any(|f| f.link_name.as_deref() == Some(UP)) => NONE.to_string(),
        false => String::new(),
    }
}

impl Emitter<'_> {
    /// Whether the function with `body` has a frame: with `--stack`, if it calls anything.
    pub(crate) fn has_frame(&self, body: &Body) -> bool {
        self.stack
            && (body.blocks.iter().flat_map(|b| &b.stmts)).any(|stmt| match &stmt.kind {
                StatementKind::Assign(_, rvalue) => calls(rvalue),
                StatementKind::Drop { .. } => true,
                _ => false,
            })
    }

    /// Links `func`'s frame in, where it starts.
    pub(crate) fn frame_start(&mut self, func: &Function) {
        let file = std::path::Path::new(func.span.source.identifier())
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.line(format!(
            "    som_stack_frame {FRAME} = {{ som_stack_top, {}, {} }}; som_stack_top = &{FRAME};",
            c_string(file.as_bytes()),
            c_string(self.shown(func).as_bytes())
        ));
    }

    /// `func` as a stack names it: without the types it's for, `som::iter::Map::next`, and a closure by the
    /// function it's written in, `a closure in smoothed`, as a failure's own place does.
    fn shown(&self, func: &Function) -> String {
        if !is_closure(func) {
            return without_types(&func.name);
        }
        let within = |f: &&Function| {
            let (outer, inner) = (&f.span, &func.span);
            f.body.is_some()
                && !is_closure(f)
                && outer.length > inner.length
                && outer.source.identifier() == inner.source.identifier()
                && outer.start_offset <= inner.start_offset
                && inner.start_offset + inner.length <= outer.start_offset + outer.length
        };
        match self.mir.funcs.iter().filter(within).min_by_key(|f| f.span.length) {
            Some(f) => format!("a closure in {}", without_types(&f.name)),
            None => "a closure".to_string(),
        }
    }
}

/// Whether `func` is a closure's, named by its line: `closure_14`, or `callback_14` for one given where a
/// `fn(…)` is expected.
fn is_closure(func: &Function) -> bool {
    ["closure_", "callback_"].iter().any(|start| func.name.starts_with(start))
}

/// `name` without what's in `<…>`, but for what drops a value, which is named by the value's type:
/// `drop<List<i32>>`.
fn without_types(name: &str) -> String {
    if name.starts_with("drop<") || name.starts_with("any drop<") {
        return name.to_string();
    }
    let (mut out, mut depth, mut last) = (String::new(), 0usize, ' ');
    for c in name.chars() {
        match c {
            '<' => depth += 1,
            // Not a function type's `->`.
            '>' if last != '-' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
        last = c;
    }
    out
}

/// Whether `rvalue` runs another function of the program.
pub(crate) fn calls(rvalue: &Rvalue) -> bool {
    matches!(rvalue, Rvalue::Call { .. } | Rvalue::CallIndirect { .. })
}

/// Says the call made next is at `span`.
pub(crate) fn at(span: &Span) -> String {
    format!("    {FRAME}.line = {}; {FRAME}.column = {};", span.start.line, span.start.col)
}

/// Takes the function's frame out, where it returns.
pub(crate) fn end() -> String {
    format!("    som_stack_top = {FRAME}.up;")
}
