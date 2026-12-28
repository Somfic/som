//! A function the shader reaches, in WGSL: its signature, then its body.

use som_base::message::code;
use som_base::{Message, Span, msg};
use som_lang::{LangStruct, Stage};
use som_mir::builtins::{GpuValue, Implementation, implementation};
use som_mir::*;
use std::collections::{BTreeMap, HashMap, HashSet};

use crate::error::{NoGpu, Problem};
use crate::names::ident;
use crate::types::Scalar;
use crate::{Bound, Translator, UniformKind};

/// The name of the variable holding which block runs next.
const NEXT: &str = "bb";
/// Said of what only a kernel can ask, called elsewhere.
const OUTSIDE_KERNEL: &str = " outside a kernel";
const ONLY_KERNELS: &str = "only a kernel's threads run in groups";

impl Translator<'_> {
    /// Translates `func`, or says why it can't be.
    pub(crate) fn function(&mut self, func: FuncId, bound: Bound) {
        let mir = self.mir;
        let function = &mir.funcs[func];
        let Some(body) = &function.body else {
            unreachable!("only functions with bodies are reached")
        };
        let mut b = Body {
            func,
            body,
            names: local_names(body),
            aliases: HashMap::new(),
            constants: HashMap::new(),
            uniform: HashMap::new(),
            bound,
            snapshots: BTreeMap::new(),
            span: function.span.clone(),
        };
        match b.translate(self) {
            Ok(texts) => self.functions.push(texts),
            Err(problem) => self.fail(func, problem),
        }
    }
}

/// Each local's WGSL name: a named one's name and number, a temporary's `t` and number, and
/// what's returned `ret`.
fn local_names(body: &som_mir::Body) -> Vec<String> {
    let mut names = vec![String::new(); body.locals.slots()];
    for (local, decl) in body.locals.iter_with_ids() {
        names[local.index()] = match (&decl.name, local == RETURN) {
            (_, true) => "ret".into(),
            (Some(name), _) => format!("{}_{}", ident(name), local.index()),
            (None, _) => format!("t{}", local.index()),
        };
    }
    names
}

pub(crate) struct Body<'a> {
    pub(crate) func: FuncId,
    pub(crate) body: &'a som_mir::Body,
    names: Vec<String>,
    /// Each reference, as the place it refers to written out: a parameter's is its name.
    aliases: HashMap<Local, String>,
    /// Each local only ever holding a declared `@const`: its name.
    constants: HashMap<Local, String>,
    /// The references to part of the uniforms, by its path: read from where it is.
    uniform: HashMap<Local, String>,
    /// This copy's parameters bound to the uniforms.
    bound: Bound,
    /// The copies of indexes a reference's place reads, made where the reference is: each
    /// copy's name and the local it copies. The place stays the one borrowed even if the
    /// local holding the index changes after.
    snapshots: BTreeMap<Local, Vec<(String, Local)>>,
    /// The statement being translated, for problems.
    pub(crate) span: Span,
}

impl Body<'_> {
    fn local_ty(&self, local: Local) -> TypeId {
        self.body.locals[local].ty
    }

    fn name(&self, local: Local) -> &str {
        &self.names[local.index()]
    }

    fn no_gpu(&self, no: NoGpu, what: Option<Message>) -> Problem {
        no.at(&self.span, what.unwrap_or_else(|| "used here".into()))
    }

    /// The function's prototype and definition.
    fn translate(&mut self, t: &mut Translator) -> Result<(String, String), Problem> {
        let prototype = self.signature(t)?;
        self.find_aliases(t)?;

        // Locals, each declared once at the top: WGSL has no `StorageLive`.
        let mut lines = Vec::new();
        for (local, decl) in self.body.locals.iter_with_ids() {
            let is_param = (1..=self.body.arg_count).contains(&local.index());
            if is_param
                || self.aliases.contains_key(&local)
                || self.constants.contains_key(&local)
                || t.is_unit(decl.ty)
            {
                continue;
            }
            self.span = decl.span.clone();
            if t.is_handle(decl.ty) {
                let what = match t.is_lang(decl.ty, LangStruct::Texture)
                    || t.is_lang(decl.ty, LangStruct::Written)
                    || t.is_lang(decl.ty, LangStruct::Volume)
                    || t.is_lang(decl.ty, LangStruct::WrittenVolume)
                {
                    true => "texture",
                    false => "buffer",
                };
                return Err(Problem {
                    message: format!("a shader can't keep a {what} in a variable").into(),
                    span: decl.span.clone(),
                    label: match &decl.name {
                        Some(name) => msg![code(name), " holds a ", what],
                        None => format!("this holds a {what}").into(),
                    },
                    hint: Some(msg![
                        "use it where it's named, ",
                        code("u.image.sample(uv)"),
                        ", or pass a ",
                        code("&Texture")
                    ]),
                });
            }
            let what = match &decl.name {
                Some(name) => msg![code(name), " is a ", t.ty_part(decl.ty)],
                None => msg!["this is a ", t.ty_part(decl.ty)],
            };
            let ty = t.ty(decl.ty).map_err(|no| self.no_gpu(no, Some(what)))?;
            lines.push(declare(self.name(local), &ty));
        }
        for snapshots in self.snapshots.values() {
            for (name, _) in snapshots {
                lines.push(declare(name, Scalar::Uint.name()));
            }
        }

        // With `--profile`, each call counted: but not a property's, which only reads a part.
        let mir = t.mir;
        let function = &mir.funcs[self.func];
        let name = crate::short_fn(&function.name);
        let label = (!function.prop).then(|| format!("fn {name} {}", crate::place(&function.span)));
        if let Some(tally) = label.and_then(|label| t.tally(label)) {
            lines.push(format!("    {tally}"));
        }

        let ret = self.ret(t)?;
        let body = self.body;
        // A block only a `goto` from one other block reaches runs as the end of that one.
        let mut reached_from: HashMap<BlockId, usize> = HashMap::new();
        for block in body.blocks.iter() {
            for to in block.terminator.kind.successors() {
                *reached_from.entry(to).or_default() += 1;
            }
        }
        let entry = BlockId::new(0);
        let joined: HashSet<BlockId> = (body.blocks.iter_with_ids())
            .filter_map(|(id, block)| match block.terminator.kind {
                TerminatorKind::Goto(to) if to != entry && to != id && reached_from[&to] == 1 => {
                    Some(to)
                }
                _ => None,
            })
            .collect();
        // Blocks nothing reaches, like the end of a function whose every branch returns, are
        // left out.
        let mut reachable = HashSet::from([entry]);
        let mut stack = vec![entry];
        while let Some(id) = stack.pop() {
            for to in body.blocks[id].terminator.kind.successors() {
                if reachable.insert(to) {
                    stack.push(to);
                }
            }
        }
        let heads: Vec<BlockId> = (body.blocks.iter_with_ids())
            .map(|(id, _)| id)
            .filter(|id| reachable.contains(id) && !joined.contains(id))
            .collect();
        let chain_end = |mut id: BlockId| loop {
            match body.blocks[id].terminator.kind {
                TerminatorKind::Goto(to) if joined.contains(&to) => id = to,
                ref kind => return kind,
            }
        };
        let straight = heads == [entry]
            && matches!(
                chain_end(entry),
                TerminatorKind::Return | TerminatorKind::Unreachable
            );
        if straight {
            self.chain(t, entry, &joined, &ret, &mut lines, "    ")?;
        } else if let Some(nodes) = crate::structure::structure(body) {
            // `if`s and loops, as the program was written.
            self.nodes(t, &nodes, &ret, &mut lines, 1)?;
            // A function ending in a loop that only returns: WGSL wants every path to.
            if let Some(zero) = &ret
                && matches!(nodes.last(), Some(crate::structure::Node::Loop { .. }))
            {
                lines.push(format!("    return {zero};"));
            }
        } else {
            // Any shape of control flow: a `switch` on the block to run, in a loop. WGSL has
            // no `goto`.
            lines.push(format!("    var {NEXT}: u32 = 0u;"));
            lines.push("    for (;;) {".into());
            lines.push(format!("        switch ({NEXT}) {{"));
            for head in heads {
                lines.push(format!("        case {}u: {{", head.index()));
                self.chain(t, head, &joined, &ret, &mut lines, "            ")?;
                lines.push("        }".into());
            }
            // WGSL's `switch` has to have one.
            lines.push("        default: {}".into());
            lines.push("        }".into());
            lines.push("    }".into());
            // Never reached; WGSL wants every path to return.
            if let Some(zero) = &ret {
                lines.push(format!("    return {zero};"));
            }
        }
        let definition = format!("{} {{\n{}\n}}\n", prototype, lines.join("\n"));
        Ok((prototype, definition))
    }

    /// Where a loop of `body` starts: its first block's first statement, or what it ends with.
    fn loop_span(&self, body: &[crate::structure::Node]) -> Option<Span> {
        let first = body.iter().find_map(|node| match node {
            crate::structure::Node::Block(id) => Some(*id),
            _ => None,
        })?;
        let block = &self.body.blocks[first];
        Some(match block.stmts.first() {
            Some(statement) => statement.span.clone(),
            None => block.terminator.span.clone(),
        })
    }

    /// Structured control flow, `depth` levels in.
    fn nodes(
        &mut self,
        t: &mut Translator,
        nodes: &[crate::structure::Node],
        ret: &Option<String>,
        lines: &mut Vec<String>,
        depth: usize,
    ) -> Result<(), Problem> {
        use crate::structure::Node;
        let indent = "    ".repeat(depth);
        for node in nodes {
            match node {
                Node::Block(id) => {
                    for statement in &self.body.blocks[*id].stmts {
                        self.statement(t, statement, lines, &indent)?;
                    }
                }
                Node::If {
                    on,
                    then,
                    otherwise,
                } => {
                    let block = &self.body.blocks[*on];
                    self.span = block.terminator.span.clone();
                    let TerminatorKind::Branch { condition, .. } = &block.terminator.kind else {
                        unreachable!("an `if` is on a branch")
                    };
                    let (goes_by, on) = (condition, self.span.clone());
                    let condition = self.operand(t, condition)?;
                    // Only an `else`: the condition turned around, `if (!c)`.
                    let (mut then_lines, mut otherwise_lines) = (Vec::new(), Vec::new());
                    self.nodes(t, then, ret, &mut then_lines, depth + 1)?;
                    self.nodes(t, otherwise, ret, &mut otherwise_lines, depth + 1)?;
                    self.span = on;
                    self.count_ways(t, goes_by, &mut then_lines, &mut otherwise_lines);
                    match (then_lines.is_empty(), otherwise_lines.is_empty()) {
                        (true, true) => {}
                        (true, false) => {
                            lines.push(format!("{indent}if (!{condition}) {{"));
                            lines.append(&mut otherwise_lines);
                            lines.push(format!("{indent}}}"));
                        }
                        (false, empty) => {
                            lines.push(format!("{indent}if ({condition}) {{"));
                            lines.append(&mut then_lines);
                            if !empty {
                                lines.push(format!("{indent}}} else {{"));
                                lines.append(&mut otherwise_lines);
                            }
                            lines.push(format!("{indent}}}"));
                        }
                    }
                }
                Node::Loop { body, continuing } => {
                    lines.push(format!("{indent}loop {{"));
                    // With `--profile`, each time round counted, by where the loop starts.
                    if let Some(span) = self.loop_span(body) {
                        let mir = t.mir;
                        let name = crate::short_fn(&mir.funcs[self.func].name);
                        let label = format!("loop {name} {}", crate::place(&span));
                        if let Some(tally) = t.tally(label) {
                            lines.push(format!("{indent}    {tally}"));
                        }
                    }
                    self.nodes(t, body, ret, lines, depth + 1)?;
                    // A `for`'s step, where a `continue` goes.
                    if let Some(step) = continuing {
                        lines.push(format!("{indent}    continuing {{"));
                        for statement in &self.body.blocks[*step].stmts {
                            self.statement(t, statement, lines, &format!("{indent}        "))?;
                        }
                        lines.push(format!("{indent}    }}"));
                    }
                    lines.push(format!("{indent}}}"));
                }
                Node::Break => lines.push(format!("{indent}break;")),
                Node::Continue => lines.push(format!("{indent}continue;")),
                Node::Return(id) => {
                    let block = &self.body.blocks[*id];
                    self.span = block.terminator.span.clone();
                    lines.push(format!(
                        "{indent}{}",
                        self.end(t, &block.terminator.kind, ret)?
                    ));
                }
            }
        }
        Ok(())
    }

    /// Block `id`, then each block joined to it in turn, then where the last one goes.
    fn chain(
        &mut self,
        t: &mut Translator,
        mut id: BlockId,
        joined: &HashSet<BlockId>,
        ret: &Option<String>,
        lines: &mut Vec<String>,
        indent: &str,
    ) -> Result<(), Problem> {
        loop {
            let block = &self.body.blocks[id];
            for statement in &block.stmts {
                self.statement(t, statement, lines, indent)?;
            }
            match block.terminator.kind {
                TerminatorKind::Goto(to) if joined.contains(&to) => id = to,
                ref kind => {
                    self.span = block.terminator.span.clone();
                    lines.push(format!("{indent}{}", self.end(t, kind, ret)?));
                    return Ok(());
                }
            }
        }
    }

    /// What `return` gives if the function returns a value: a zero of its type, for paths
    /// that never get there.
    fn ret(&self, t: &mut Translator) -> Result<Option<String>, Problem> {
        let ty = t.mir.funcs[self.func].ret;
        if t.is_unit(ty) {
            return Ok(None);
        }
        t.zero(ty)
            .map(Some)
            .map_err(|no| self.no_gpu(no, Some("returned here".into())))
    }

    fn end(
        &mut self,
        t: &mut Translator,
        kind: &TerminatorKind,
        ret: &Option<String>,
    ) -> Result<String, Problem> {
        Ok(match kind {
            TerminatorKind::Goto(to) => format!("{NEXT} = {}u; break;", to.index()),
            TerminatorKind::Branch {
                condition,
                then,
                otherwise,
            } => {
                let condition = self.operand(t, condition)?;
                format!(
                    "{NEXT} = select({}u, {}u, {condition}); break;",
                    otherwise.index(), then.index()
                )
            }
            TerminatorKind::Return => match ret {
                Some(_) => "return ret;".into(),
                None => "return;".into(),
            },
            // Never reached.
            TerminatorKind::Unreachable => match ret {
                Some(zero) => format!("return {zero};"),
                None => "return;".into(),
            },
        })
    }

    fn signature(&mut self, t: &mut Translator) -> Result<String, Problem> {
        let function = &t.mir.funcs[self.func];
        self.span = crate::head(&function.span);
        let ret = (t.ty(function.ret))
            .map_err(|no| self.no_gpu(no, Some(msg!["it returns a ", t.ty_part(function.ret)])))?;
        let mut params = Vec::new();
        for (i, &param) in function.params.iter().enumerate() {
            let local = Local::new(i + 1);
            let decl = &self.body.locals[local];
            if t.is_unit(param) {
                continue;
            }
            // Part of the uniforms: not passed, read where it is.
            if let Some((_, path)) = self.bound.iter().find(|(index, _)| *index == i) {
                let node = &t.uniform_nodes[path];
                self.aliases.insert(local, node.value.clone());
                self.uniform.insert(local, path.clone());
                continue;
            }
            self.span = decl.span.clone();
            let (mutable, ty) = match t.mir.types.get(param) {
                Ty::Ref { mutable, to }
                    if !matches!(t.mir.types.get(*to), Ty::Slice(_) | Ty::Str) =>
                {
                    // A `&mut` is a pointer, read through.
                    let name = &self.names[local.index()];
                    let alias = match *mutable {
                        true => format!("(*{name})"),
                        false => name.clone(),
                    };
                    self.aliases.insert(local, alias);
                    (*mutable, *to)
                }
                _ => (false, param),
            };
            let what = match &decl.name {
                Some(name) => msg![code(name), " is a ", t.ty_part(param)],
                None => msg!["it takes a ", t.ty_part(param)],
            };
            let native = t.ty(ty).map_err(|no| self.no_gpu(no, Some(what)))?;
            let name = self.name(local);
            params.push(match mutable {
                true => format!("{name}: ptr<function, {native}>"),
                false => format!("{name}: {native}"),
            });
        }
        let name = t.func_name(self.func, &self.bound);
        Ok(match t.is_unit(function.ret) {
            true => format!("fn {name}({})", params.join(", ")),
            false => format!("fn {name}({}) -> {ret}", params.join(", ")),
        })
    }

    /// Each `gpu::shared()` a local is made from: a `var<workgroup>` of its own, which the
    /// local stands for wherever it's used, and is bound to in the functions it's given to,
    /// as a buffer among the uniforms is.
    fn shared_memory(&mut self, t: &mut Translator) -> Result<(), Problem> {
        let body = self.body;
        for block in body.blocks.iter() {
            for statement in &block.stmts {
                let StatementKind::Assign(place, Rvalue::Call { func, .. }) = &statement.kind
                else {
                    continue;
                };
                if !t.mir.funcs[*func].name.starts_with("som::gpu::shared<")
                    || !place.projection.is_empty()
                {
                    continue;
                }
                self.span = statement.span.clone();
                if t.mir.stages.get(&t.entry) != Some(&som_lang::Stage::Compute) {
                    return Err(Problem {
                        message: msg![code("Shared"), " memory outside a kernel"],
                        span: self.span.clone(),
                        label: "made here".into(),
                        hint: Some(msg![
                            "only a kernel's threads run in groups that share memory"
                        ]),
                    });
                }
                let ty = body.locals[place.local].ty;
                let Ty::Struct(_, args) = t.mir.types.get(ty).clone() else {
                    unreachable!("`shared()` gives a `Shared`")
                };
                let (Some(&item), Some(&count)) = (args.first(), args.get(1)) else {
                    unreachable!("a `Shared` has an item type and a count")
                };
                let native = t
                    .ty(item)
                    .map_err(|no| self.no_gpu(no, Some("its items".into())))?;
                let count = t.mir.types.len(count);
                let name = t.unique("som_shared".into());
                t.workgroup
                    .push(format!("var<workgroup> {name}: array<{native}, {count}>;"));
                let path = format!("<{name}>");
                t.uniform_node(&path, ty, name.clone(), crate::UniformKind::Member);
                self.uniform.insert(place.local, path);
                self.aliases.insert(place.local, name);
            }
        }
        Ok(())
    }

    /// Each local reference's place: references aren't values on the GPU, so each use of one
    /// is the place it refers to.
    fn find_aliases(&mut self, t: &mut Translator) -> Result<(), Problem> {
        self.constant_aliases(t)?;
        self.shared_memory(t)?;
        let body = self.body;
        let is_ref = |t: &Translator, local: Local| {
            matches!(t.mir.types.get(body.locals[local].ty), Ty::Ref { .. })
        };
        // A reference is made before it's copied, but not always in an earlier block.
        loop {
            let mut progress = false;
            for block in body.blocks.iter() {
                for statement in &block.stmts {
                    let StatementKind::Assign(place, rvalue) = &statement.kind else {
                        continue;
                    };
                    let local = place.local;
                    if !place.projection.is_empty()
                        || !is_ref(t, local)
                        || (1..=body.arg_count).contains(&local.index())
                    {
                        continue;
                    }
                    // To what holds nothing, a closure that captures only functions: it's in no place, and
                    // nothing it's given to takes it.
                    if t.is_unit(body.locals[local].ty) {
                        progress |= self.aliases.insert(local, String::new()).is_none();
                        continue;
                    }
                    self.span = statement.span.clone();
                    let text = match rvalue {
                        Rvalue::Ref { place, .. } => {
                            let base = place.local;
                            if is_ref(t, base) && !self.aliases.contains_key(&base) {
                                continue;
                            }
                            // To a part of the uniforms: that part, read where it is.
                            if let Some(path) = self.uniform_path(t, place) {
                                self.uniform.insert(local, path.clone());
                                t.uniform_nodes[&path].value.clone()
                            } else {
                                self.snapshots.remove(&local);
                                self.place(t, place, Some(local))?
                            }
                        }
                        Rvalue::Use(Operand::Copy(from) | Operand::Move(from))
                            if from.projection.is_empty() =>
                        {
                            if let Some(path) = self.uniform.get(&from.local).cloned() {
                                self.uniform.insert(local, path);
                            }
                            match self.aliases.get(&from.local) {
                                Some(text) => text.clone(),
                                None => continue,
                            }
                        }
                        // `display[i]` of a `Synced`: the item read from its buffer, which is
                        // what reading through the reference reads.
                        Rvalue::Call { func, args }
                            if t.mir.funcs[*func].name.starts_with("som::gpu::Synced::at<") =>
                        {
                            let made = |op: &Operand| match op {
                                Operand::Copy(p) | Operand::Move(p) => {
                                    !is_ref(t, p.local)
                                        || self.aliases.contains_key(&p.local)
                                        || self.uniform.contains_key(&p.local)
                                }
                                Operand::Const(_) => true,
                            };
                            if !args.iter().all(made) {
                                continue;
                            }
                            let Ty::Ref { to, .. } = *t.mir.types.get(t.mir.funcs[*func].ret) else {
                                unreachable!("`at` gives a reference")
                            };
                            let texts = (args.iter())
                                .map(|op| self.operand(t, op))
                                .collect::<Result<Vec<_>, _>>()?;
                            let [buffer, index] = &texts[..] else {
                                unreachable!("`at` takes the `Synced` and an index")
                            };
                            t.buffer_get(to, buffer, index).map_err(|no| self.no_gpu(no, None))?
                        }
                        Rvalue::Call { func, .. } => {
                            let name = crate::short_fn(&t.mir.funcs[*func].name);
                            return Err(Problem {
                                message: msg![
                                    "a shader can't use the reference ",
                                    code(&name),
                                    " returns"
                                ],
                                span: statement.span.clone(),
                                label: msg![code(format!("{name}(…)")), " is called here"],
                                hint: Some(
                                    "on the GPU, references only go into calls: return a copy"
                                        .into(),
                                ),
                            });
                        }
                        _ => return Err(self.kept_reference()),
                    };
                    match self.aliases.get(&local) {
                        Some(existing) if *existing != text => {
                            return Err(Problem {
                                message: "a shader can't have a reference that refers to \
                                          different places"
                                    .into(),
                                span: statement.span.clone(),
                                label: "it refers to another place here".into(),
                                hint: Some("copy the value instead".into()),
                            });
                        }
                        Some(_) => {}
                        None => {
                            self.aliases.insert(local, text);
                            progress = true;
                        }
                    }
                }
            }
            if !progress {
                break;
            }
        }
        Ok(())
    }

    /// Each local only ever given one declared `@const`, `t4 = WALLS;`: that constant, read
    /// where it's declared rather than copied into the function first.
    fn constant_aliases(&mut self, t: &mut Translator) -> Result<(), Problem> {
        let body = self.body;
        let mut given: HashMap<Local, Vec<Option<&Const>>> = HashMap::new();
        let mut changed: HashSet<Local> = HashSet::new();
        for block in body.blocks.iter() {
            for statement in &block.stmts {
                let StatementKind::Assign(place, rvalue) = &statement.kind else {
                    continue;
                };
                if let Rvalue::Ref {
                    mutable: true,
                    place,
                } = rvalue
                {
                    changed.insert(place.local);
                }
                if !place.projection.is_empty() {
                    changed.insert(place.local);
                    continue;
                }
                let constant = match rvalue {
                    Rvalue::Use(Operand::Const(c)) => Some(c),
                    _ => None,
                };
                given.entry(place.local).or_default().push(constant);
            }
        }
        for (local, values) in given {
            let param = (1..=body.arg_count).contains(&local.index());
            if local == RETURN || param || changed.contains(&local) {
                continue;
            }
            if let [Some(c)] = values[..] {
                self.span = body.locals[local].span.clone();
                if let Some(name) = t.declared(c).map_err(|no| self.no_gpu(no, None))? {
                    self.constants.insert(local, name);
                }
            }
        }
        Ok(())
    }

    fn kept_reference(&self) -> Problem {
        Problem {
            message: "a shader can't keep a reference".into(),
            span: self.span.clone(),
            label: "kept here".into(),
            hint: Some(msg![
                "on the GPU, a ",
                code("&"),
                " can only be passed to a function"
            ]),
        }
    }

    /// `place` written out. With `snapshot`, it's the place reference `snapshot` refers to,
    /// so the indexes it reads are copied where it's made.
    fn place(
        &mut self,
        t: &mut Translator,
        place: &Place,
        snapshot: Option<Local>,
    ) -> Result<String, Problem> {
        if self.uniform.contains_key(&place.local) {
            return self.uniform_place(t, place, snapshot);
        }
        let mut ty = self.local_ty(place.local);
        if let Some(name) = self.constants.get(&place.local) {
            return self.projected(t, name.clone(), ty, &place.projection, snapshot);
        }
        let mut projections = place.projection.iter();
        let text = match self.aliases.get(&place.local) {
            Some(alias) => {
                match projections.next() {
                    Some(Projection::Deref) => {}
                    // The reference itself, as a value.
                    _ => return Err(self.kept_reference()),
                }
                let Ty::Ref { to, .. } = t.mir.types.get(ty) else {
                    unreachable!("only references are aliases")
                };
                ty = *to;
                alias.clone()
            }
            None => self.name(place.local).to_string(),
        };
        self.projected(t, text, ty, projections.as_slice(), snapshot)
    }

    /// `projections` of `text`, a `ty`, written out.
    fn projected(
        &mut self,
        t: &mut Translator,
        mut text: String,
        mut ty: TypeId,
        projections: &[Projection],
        snapshot: Option<Local>,
    ) -> Result<String, Problem> {
        for projection in projections {
            match *projection {
                Projection::Deref => return Err(self.kept_reference()),
                // A `Vector`'s array is the vector itself.
                Projection::Field(0) if t.vector(ty).is_some() => {
                    ty = t
                        .mir
                        .project(ty, Projection::Field(0))
                        .expect("validated MIR");
                }
                // A texture or buffer among the uniforms is the global it's bound to: found by
                // its name, or its path, `camera.sky`, in a struct among them.
                Projection::Field(index)
                    if t.uniform_paths.contains_key(&ty)
                        && (t.mir.project(ty, Projection::Field(index)))
                            .is_some_and(|f| t.is_handle(f)) =>
                {
                    let Ty::Struct(def, args) = t.mir.types.get(ty) else {
                        unreachable!("uniforms are a struct")
                    };
                    let name = t.mir.struct_def(*def, args).fields[index].0.clone();
                    let Some(prefix) = t.uniform_paths[&ty].clone() else {
                        return Err(Problem {
                            message: msg![
                                "the uniforms hold ",
                                code(t.display(ty)),
                                " more than once, so its texture isn't in one place"
                            ],
                            span: self.span.clone(),
                            label: msg!["its ", code(&name), " is read here"],
                            hint: Some("hold the texture once, in a struct of its own or among the uniforms".into()),
                        });
                    };
                    text = format!("{prefix}{name}");
                    if let Some(global) = t.textures.get(&text) {
                        text = global.clone();
                    }
                    ty = t
                        .mir
                        .project(ty, Projection::Field(index))
                        .expect("validated MIR");
                }
                // A buffer's or atomics' `len`: how many items its storage holds.
                Projection::Field(index)
                    if (t.is_lang(ty, LangStruct::Buffer)
                        || t.is_lang(ty, LangStruct::Scattered)
                        || t.is_lang(ty, LangStruct::Atomic))
                        && let Ty::Struct(def, args) = t.mir.types.get(ty).clone()
                        && t.mir
                            .struct_def(def, &args)
                            .fields
                            .get(index)
                            .is_some_and(|(n, _)| n == "len") =>
                {
                    let words = match t.is_lang(ty, LangStruct::Atomic) {
                        true => 1,
                        false => t.units(args[0], &text).map_err(|no| self.no_gpu(no, None))?,
                    };
                    ty = t
                        .mir
                        .project(ty, Projection::Field(index))
                        .expect("validated MIR");
                    text = format!("(arrayLength(&{text}) / {words}u)");
                }
                // A texture's or depth map's `width` and `height`: its size, as the GPU has it.
                Projection::Field(index)
                    if (t.is_lang(ty, LangStruct::Texture) || t.is_lang(ty, LangStruct::Written) || t.is_lang(ty, LangStruct::DepthMap))
                        && let Ty::Struct(def, args) = t.mir.types.get(ty).clone()
                        && t.mir
                            .struct_def(def, &args)
                            .fields
                            .get(index)
                            .is_some_and(|(n, _)| n == "width" || n == "height") =>
                {
                    let is_width = t.mir.struct_def(def, &args).fields[index].0 == "width";
                    let level = match t.is_lang(ty, LangStruct::Texture) || t.is_lang(ty, LangStruct::DepthMap) {
                        true => ", 0",
                        false => "",
                    };
                    ty = t
                        .mir
                        .project(ty, Projection::Field(index))
                        .expect("validated MIR");
                    let axis = if is_width { "x" } else { "y" };
                    text = format!("i32(textureDimensions({text}{level}).{axis})");
                }
                // An image's `width`, which the host gives as a uniform, and `height`, how many
                // rows its storage holds.
                Projection::Field(index)
                    if t.is_lang(ty, LangStruct::Image)
                        && let Ty::Struct(def, args) = t.mir.types.get(ty).clone()
                        && t.mir
                            .struct_def(def, &args)
                            .fields
                            .get(index)
                            .is_some_and(|(n, _)| n == "width" || n == "height") =>
                {
                    let Ty::Struct(def, args) = t.mir.types.get(ty).clone() else {
                        unreachable!("an image is a struct")
                    };
                    let is_width = t.mir.struct_def(def, &args).fields[index].0 == "width";
                    let width = t
                        .image_widths
                        .get(&text)
                        .cloned()
                        .expect("an image is read where it's bound");
                    let words = t.words(args[0]).map_err(|no| self.no_gpu(no, None))?;
                    ty = t
                        .mir
                        .project(ty, Projection::Field(index))
                        .expect("validated MIR");
                    text = match is_width {
                        true => width,
                        false => format!("(arrayLength(&{text}) / {words}u / {width})"),
                    };
                }
                Projection::Field(index) => {
                    let member = match t.mir.types.get(ty) {
                        Ty::Ref { .. } => return Err(self.kept_reference()),
                        _ => (t.member_name(ty, index)).map_err(|no| self.no_gpu(no, None))?,
                    };
                    ty = t
                        .mir
                        .project(ty, Projection::Field(index))
                        .expect("validated MIR");
                    text = format!("{text}.{member}");
                }
                Projection::Index(index) => {
                    let index_text = self.index_text(index, snapshot);
                    ty = t
                        .mir
                        .project(ty, Projection::Index(index))
                        .expect("validated MIR");
                    text = format!("{text}[{index_text}]");
                }
            }
        }
        Ok(text)
    }

    /// Local `index` as an index: with `snapshot`, a copy of it made where reference
    /// `snapshot` is.
    fn index_text(&mut self, index: Local, snapshot: Option<Local>) -> String {
        match snapshot {
            Some(reference) => {
                let copies = self.snapshots.entry(reference).or_default();
                let name = format!("{}_i{}", self.names[reference.index()], copies.len());
                copies.push((name.clone(), index));
                name
            }
            None => self.name(index).to_string(),
        }
    }

    /// The path of the part of the uniforms `place` is, if it's a whole part: `camera` for
    /// `(*u).camera`, where `u` refers to the uniforms.
    /// Where among the uniforms what `place` holds is, given to a function: a local that's a
    /// part of them, or a handle read through the references and fields that lead to it, as a
    /// closure a closure captures holds the `&` to a texture it captured.
    fn bound_path(&self, t: &Translator, place: &Place) -> Option<String> {
        if place.projection.is_empty() {
            return self.uniform.get(&place.local).cloned();
        }
        let path = self.uniform_path(t, place)?;
        t.is_handle(t.uniform_nodes[&path].ty).then_some(path)
    }

    /// The path of the uniform `place` holds, itself or as a copy made of it to give to a call.
    pub(crate) fn uniform_read(&self, t: &Translator, place: &Place) -> Option<String> {
        if let Some(path) = self.uniform_path(t, place) {
            return Some(path);
        }
        if !place.projection.is_empty() || self.body.locals[place.local].name.is_some() {
            return None;
        }
        let mut given = (self.body.blocks.iter()).flat_map(|b| &b.stmts).filter_map(|s| match &s.kind {
            StatementKind::Assign(to, value) if to.local == place.local => Some(value),
            _ => None,
        });
        match (given.next(), given.next()) {
            (Some(Rvalue::Use(Operand::Copy(from) | Operand::Move(from))), None) => self.uniform_read(t, from),
            _ => None,
        }
    }

    fn uniform_path(&self, t: &Translator, place: &Place) -> Option<String> {
        let mut path = self.uniform.get(&place.local)?.clone();
        // A `Shared` local: the memory itself.
        if place.projection.is_empty() && t.is_lang(t.uniform_nodes[&path].ty, LangStruct::Shared) {
            return Some(path);
        }
        let mut projections = place.projection.iter();
        if !matches!(projections.next(), Some(Projection::Deref)) {
            return None;
        }
        for projection in projections {
            let node = &t.uniform_nodes[&path];
            // Through the reference a closure captures a buffer by: the buffer.
            if matches!(projection, Projection::Deref) && t.is_handle(node.ty) {
                continue;
            }
            let (UniformKind::Struct, Projection::Field(index)) = (&node.kind, projection) else {
                return None;
            };
            path = child_path(t, &path, node.ty, *index);
        }
        Some(path)
    }

    /// `place`, in the uniforms: each part read where it is in `som_u`, an item of an array
    /// or a matrix's column by itself, without making the whole.
    fn uniform_place(
        &mut self,
        t: &mut Translator,
        place: &Place,
        snapshot: Option<Local>,
    ) -> Result<String, Problem> {
        let mut path = self.uniform[&place.local].clone();
        let projections = &place.projection[..];
        let Some((Projection::Deref, mut rest)) = projections.split_first() else {
            return Err(self.kept_reference());
        };
        loop {
            let node = t.uniform_nodes[&path].clone();
            match (&node.kind, rest) {
                (UniformKind::Struct, [Projection::Field(index), more @ ..]) => {
                    path = child_path(t, &path, node.ty, *index);
                    rest = more;
                }
                // Through the reference a closure captures a buffer by: the buffer.
                (_, [Projection::Deref, more @ ..]) if t.is_handle(node.ty) => rest = more,
                (UniformKind::Slots { member, swizzle }, [Projection::Index(index), more @ ..]) => {
                    let item = t
                        .mir
                        .project(node.ty, Projection::Index(*index))
                        .expect("validated MIR");
                    let index_text = self.index_text(*index, snapshot);
                    let text = format!("{member}[{index_text}]{swizzle}");
                    return self.projected(t, text, item, more, snapshot);
                }
                (
                    UniformKind::Columns { member, swizzle },
                    [Projection::Field(0), Projection::Index(index), more @ ..],
                ) => {
                    let columns = t
                        .mir
                        .project(node.ty, Projection::Field(0))
                        .expect("validated MIR");
                    let column = t
                        .mir
                        .project(columns, Projection::Index(*index))
                        .expect("validated MIR");
                    let index_text = self.index_text(*index, snapshot);
                    let text = format!("{member}[{index_text}]{swizzle}");
                    return self.projected(t, text, column, more, snapshot);
                }
                // As a whole, or a member read as it is.
                _ => return self.projected(t, node.value.clone(), node.ty, rest, snapshot),
            }
        }
    }

    fn operand(&mut self, t: &mut Translator, operand: &Operand) -> Result<String, Problem> {
        match operand {
            Operand::Const(c) => t.constant(c).map_err(|no| self.no_gpu(no, None)),
            Operand::Copy(place) | Operand::Move(place) => {
                if place.projection.is_empty()
                    && let Some(alias) = self.aliases.get(&place.local)
                {
                    return Ok(alias.clone());
                }
                self.place(t, place, None)
            }
        }
    }

    fn statement(
        &mut self,
        t: &mut Translator,
        statement: &Statement,
        lines: &mut Vec<String>,
        indent: &str,
    ) -> Result<(), Problem> {
        self.span = statement.span.clone();
        match &statement.kind {
            StatementKind::StorageLive(_) | StatementKind::StorageDead(_) => Ok(()),
            StatementKind::Drop { place, .. } => {
                let ty = t.mir.place_ty(&self.body.locals, place);
                Err(Problem {
                    message: msg!["the GPU can't clean up a ", t.ty_part(ty)],
                    span: statement.span.clone(),
                    label: "dropped here".into(),
                    hint: Some("a shader's values have to be ones that copy".into()),
                })
            }
            StatementKind::Assign(place, rvalue) => {
                // Given its constant: it's read where that's declared.
                if place.projection.is_empty() && self.constants.contains_key(&place.local) {
                    return Ok(());
                }
                if place.projection.is_empty() && self.aliases.contains_key(&place.local) {
                    // A reference made: only the indexes it reads are copied.
                    for (name, index) in self.snapshots.get(&place.local).into_iter().flatten() {
                        lines.push(format!("{indent}{name} = {};", self.name(*index)));
                    }
                    return Ok(());
                }
                let ty = t.mir.place_ty(&self.body.locals, place);
                if matches!(t.mir.types.get(ty), Ty::Ref { .. }) {
                    return Err(self.kept_reference());
                }
                let value = self.rvalue(t, rvalue, ty)?;
                if t.is_unit(ty) {
                    if rvalue.is_call() {
                        lines.push(format!("{indent}{value};"));
                    }
                    return Ok(());
                }
                let to = self.place(t, place, None)?;
                lines.push(format!("{indent}{to} = {value};"));
                Ok(())
            }
        }
    }

    fn rvalue(
        &mut self,
        t: &mut Translator,
        rvalue: &Rvalue,
        ty: TypeId,
    ) -> Result<String, Problem> {
        Ok(match rvalue {
            Rvalue::Use(op) => self.operand(t, op)?,
            Rvalue::Ref { .. } => return Err(self.kept_reference()),
            Rvalue::Binary { op, lhs, rhs } => {
                let operand_ty = t.mir.operand_ty(&self.body.locals, lhs);
                let scalar = t.scalar(operand_ty).map_err(|no| self.no_gpu(no, None))?;
                let (a, mut b) = (self.operand(t, lhs)?, self.operand(t, rhs)?);
                // WGSL shifts by a `u32`.
                if matches!(op, BinOp::ShiftLeft | BinOp::ShiftRight) {
                    b = format!("u32({b})");
                }
                binary(*op, scalar, &a, &b)
            }
            // Not made for the GPU, which can't stop: its `+` wraps.
            Rvalue::Overflows { .. } => "false".into(),
            Rvalue::Not(op) => {
                let operand_ty = t.mir.operand_ty(&self.body.locals, op);
                let text = self.operand(t, op)?;
                match t.mir.types.get(operand_ty) {
                    Ty::Bool => format!("!{text}"),
                    _ => format!("~{text}"),
                }
            }
            Rvalue::Some(op) => {
                let name = t.ty(ty).map_err(|no| self.no_gpu(no, None))?;
                format!("{name}(true, {})", self.operand(t, op)?)
            }
            Rvalue::Array { items, .. } => {
                let name = t.ty(ty).map_err(|no| self.no_gpu(no, None))?;
                let items = (items.iter())
                    .map(|op| self.operand(t, op))
                    .collect::<Result<Vec<_>, _>>()?;
                format!("{name}({})", items.join(", "))
            }
            Rvalue::Repeat { operand, .. } => {
                let name = t.ty(ty).map_err(|no| self.no_gpu(no, None))?;
                let Ty::Array { len, .. } = t.mir.types.get(ty) else {
                    unreachable!("a repeat makes an array")
                };
                let n = t.mir.types.len(*len) as usize;
                let item = self.operand(t, operand)?;
                format!("{name}({})", vec![item; n].join(", "))
            }
            Rvalue::MakeSlice { .. } => {
                return Err(NoGpu::new("slices", None).at(&self.span, "made here".into()));
            }
            Rvalue::Cast { operand, ty: to } => {
                let from = t.mir.operand_ty(&self.body.locals, operand);
                let text = self.operand(t, operand)?;
                let (from, to) = (
                    t.scalar(from).map_err(|no| self.no_gpu(no, None))?,
                    t.scalar(*to).map_err(|no| self.no_gpu(no, None))?,
                );
                match (from, to) {
                    (Some(from), Some(to)) if from == to => text,
                    (Some(_), Some(to)) => format!("{}({text})", to.name()),
                    _ => return Err(self.kept_reference()),
                }
            }
            Rvalue::Struct {
                ty: struct_ty,
                variant,
                fields,
            } => self.construct(t, *struct_ty, *variant, fields)?,
            Rvalue::Call { func, args } => self.call(t, *func, args)?,
            Rvalue::CallIndirect { .. } => {
                return Err(Problem {
                    message: "a shader can't call a function through its address".into(),
                    span: self.span.clone(),
                    label: "called here".into(),
                    hint: Some("call the function by its name".into()),
                });
            }
            Rvalue::Intrinsic { .. } => {
                return Err(Problem {
                    message: "a shader can't use raw memory".into(),
                    span: self.span.clone(),
                    label: "used here".into(),
                    hint: Some("the GPU has no memory to allocate; use arrays".into()),
                });
            }
        })
    }

    fn construct(
        &mut self,
        t: &mut Translator,
        ty: TypeId,
        variant: Option<usize>,
        fields: &[Operand],
    ) -> Result<String, Problem> {
        // A `Vector` is its array.
        if t.vector(ty).is_some() {
            return self.operand(t, &fields[0]);
        }
        let name = t.ty(ty).map_err(|no| self.no_gpu(no, None))?;
        let members = t.members(ty).map_err(|no| self.no_gpu(no, None))?;
        if members.is_empty() {
            return Ok(format!("{name}(false)"));
        }
        // An enum's variant sets its tag and its own fields; the rest are zero.
        let given: HashMap<usize, &Operand> = match variant {
            Some(variant) => {
                let Ty::Struct(def, args) = t.mir.types.get(ty) else {
                    unreachable!("variants are of enums")
                };
                let s = t.mir.struct_def(*def, args);
                s.variant_fields(variant)
                    .iter()
                    .copied()
                    .zip(fields)
                    .collect()
            }
            None => fields.iter().enumerate().collect(),
        };
        let mut parts = Vec::new();
        for (_, member_ty, index) in members {
            parts.push(match (variant, given.get(&index)) {
                (_, Some(op)) => self.operand(t, op)?,
                (Some(variant), None) if index == 0 => format!("{variant}u"),
                (_, None) => t.zero(member_ty).map_err(|no| self.no_gpu(no, None))?,
            });
        }
        Ok(format!("{name}({})", parts.join(", ")))
    }

    fn call(
        &mut self,
        t: &mut Translator,
        func: FuncId,
        args: &[Operand],
    ) -> Result<String, Problem> {
        let callee = &t.mir.funcs[func];
        let name = crate::short_fn(&callee.name);
        if t.mir.fail == Some(func) {
            return Err(Problem {
                message: "a shader can't fail".into(),
                span: self.span.clone(),
                label: "it can fail here".into(),
                hint: Some("the GPU can't stop the program, or say why".into()),
            });
        }
        if let (true, [value]) = (callee.name.starts_with(crate::variant::VARIANT), args) {
            return self.variant(t, value);
        }
        // One of WGSL's own, from an `extern "wgsl"` block; any other extern function is C's.
        let builtin = match (callee.body.is_none(), t.mir.gpu.contains(&func)) {
            (false, _) => None,
            (true, true) => Some(callee.link_name.clone().unwrap_or_else(|| name.clone())),
            (true, false) => {
                let c_name = callee.link_name.as_deref().unwrap_or(&name).to_string();
                return Err(Problem {
                    message: msg![code(&c_name), " only exists on the CPU"],
                    span: self.span.clone(),
                    label: msg![code(format!("{name}(…)")), " is called here"],
                    hint: Some(msg![
                        "a shader calls WGSL's functions instead, from ",
                        code("som::wgsl"),
                        ", inside ",
                        code("@if GPU { … }")
                    ]),
                });
            }
        };
        // What it takes and gives has to be on the GPU: said at the call, not inside it.
        // A buffer's item: read word by word, by a function made for the buffer.
        // An image's pixel a `uv` is in, and a pixel's middle as a `uv`: its height is how many
        // rows its buffer holds.
        let pixel = callee.name.starts_with("som::gpu::Image::pixel<");
        if pixel || callee.name.starts_with("som::gpu::Image::uv<") {
            let texts = (args.iter())
                .map(|op| self.operand(t, op))
                .collect::<Result<Vec<_>, _>>()?;
            let [image, at] = &texts[..] else {
                unreachable!("takes the image and a `uv` or a pixel")
            };
            let width = t
                .image_widths
                .get(image)
                .cloned()
                .expect("an image is read where it's bound");
            // Its items' size, of the `T` of the `&Image<T>` it's called on.
            let image_ty = match *t.mir.types.get(callee.params[0]) {
                Ty::Ref { to, .. } => to,
                _ => unreachable!("an image's method takes it by reference"),
            };
            let Ty::Struct(_, image_args) = t.mir.types.get(image_ty).clone() else {
                unreachable!("an image is a struct")
            };
            let words = t.words(image_args[0]).map_err(|no| self.no_gpu(no, None))?;
            let height = format!("(arrayLength(&{image}) / {words}u / {width})");
            return Ok(match pixel {
                true => format!(
                    "vec2<i32>(clamp(i32({at}.x * f32({width})), 0, i32({width}) - 1), \
                     clamp(i32({at}.y * f32({height})), 0, i32({height}) - 1))"
                ),
                false => format!(
                    "vec2<f32>((f32({at}.x) + 0.5) / f32({width}), (f32({at}.y) + 0.5) / f32({height}))"
                ),
            });
        }
        // An image's item nearest a `uv`: its height is how many rows its buffer holds.
        if callee.name.starts_with("som::gpu::Image::sample<") {
            let ret = callee.ret;
            let texts = (args.iter())
                .map(|op| self.operand(t, op))
                .collect::<Result<Vec<_>, _>>()?;
            let [image, uv] = &texts[..] else {
                unreachable!("`sample` takes the image and a `uv`")
            };
            let width = t
                .image_widths
                .get(image)
                .cloned()
                .expect("an image is read where it's bound");
            let words = t.words(ret).map_err(|no| self.no_gpu(no, None))?;
            let height = format!("(arrayLength(&{image}) / {words}u / {width})");
            // A float below 0 becomes 0 as a `u32`; past the far edge, the last.
            let x = format!("min(u32({uv}.x * f32({width})), {width} - 1u)");
            let y = format!("min(u32({uv}.y * f32({height})), {height} - 1u)");
            let index = format!("({y} * {width} + {x})");
            return (t.buffer_get(ret, image, &index)).map_err(|no| {
                let what = msg![code("sample(…)"), " gives a ", t.ty_part(ret)];
                self.no_gpu(no, Some(what))
            });
        }
        // An image's item at a position: the one that many rows and columns in.
        if callee.name.starts_with("som::gpu::Image::get<") {
            let ret = callee.ret;
            let texts = (args.iter())
                .map(|op| self.operand(t, op))
                .collect::<Result<Vec<_>, _>>()?;
            let (image, x, y) = match &texts[..] {
                [image, p] => (image, format!("{p}.x"), format!("{p}.y")),
                [image, x, y] => (image, x.clone(), y.clone()),
                _ => unreachable!("`get` takes the image and a position, or a column and a row"),
            };
            let width = t
                .image_widths
                .get(image)
                .cloned()
                .expect("an image is read where it's bound");
            // Past an edge, the item at it: the column within the row, the row within those
            // the buffer holds. The GPU's own bounds checks are off.
            let words = t.words(ret).map_err(|no| self.no_gpu(no, None))?;
            let x = format!("min(u32(max({x}, 0)), {width} - 1u)");
            let y = format!("u32(max({y}, 0))");
            let index = format!("min({y} * {width} + {x}, arrayLength(&{image}) / {words}u - 1u)");
            return (t.buffer_get(ret, image, &index)).map_err(|no| {
                let what = msg![code("get(…)"), " gives a ", t.ty_part(ret)];
                self.no_gpu(no, Some(what))
            });
        }
        // Throwing the pixel away: nothing of it is drawn, or kept as the nearest.
        if callee.name == "som::gpu::discard" {
            if t.mir.stages.get(&t.entry) != Some(&som_lang::Stage::Fragment) {
                return Err(Problem {
                    message: msg![code("gpu::discard()"), " outside a fragment shader"],
                    span: self.span.clone(),
                    label: "called here".into(),
                    hint: Some(msg!["only a fragment shader draws pixels to throw away"]),
                });
            }
            return Ok("discard".to_string());
        }
        // What only a shader knows: which pixel, instance or thread it's run for.
        let made = som_lang::BuiltinFunc::from_name(&callee.name).map(implementation);
        if let Some(Implementation::Gpu(value)) = made {
            let (stage, outside, only, given) = match value {
                GpuValue::Pixel => (
                    Stage::Fragment,
                    " outside a fragment shader",
                    "only a fragment shader is run for each pixel of a draw",
                    crate::entry::PIXEL,
                ),
                GpuValue::Instance => (
                    Stage::Vertex,
                    " outside a vertex shader",
                    "only a vertex shader is run for each instance of a draw",
                    crate::vertex::INSTANCE,
                ),
                GpuValue::Lane => (Stage::Compute, OUTSIDE_KERNEL, ONLY_KERNELS, crate::compute::LANE),
                GpuValue::Group => (Stage::Compute, OUTSIDE_KERNEL, ONLY_KERNELS, crate::compute::GROUP),
            };
            if t.mir.stages.get(&t.entry) != Some(&stage) {
                return Err(Problem {
                    message: msg![code(format!("gpu::{name}()")), outside],
                    span: self.span.clone(),
                    label: "called here".into(),
                    hint: Some(msg![only]),
                });
            }
            return Ok(given.to_string());
        }
        // Waiting for the rest of a thread's group.
        if callee.name == "som::gpu::barrier" {
            if t.mir.stages.get(&t.entry) != Some(&Stage::Compute) {
                return Err(Problem {
                    message: msg![code("gpu::barrier()"), OUTSIDE_KERNEL],
                    span: self.span.clone(),
                    label: "called here".into(),
                    hint: Some(msg![ONLY_KERNELS]),
                });
            }
            t.waits = true;
            return Ok("workgroupBarrier()".to_string());
        }
        // `Shared` memory's item read, or set.
        if let Some(method) = callee.name.strip_prefix("som::gpu::Shared::")
            && let Some(method) = method.split('<').next()
        {
            let texts = (args.iter())
                .map(|op| self.operand(t, op))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(match (method, &texts[..]) {
                ("get", [memory, index]) => format!("{memory}[{index}]"),
                ("set", [memory, index, value]) => format!("{memory}[{index}] = {value}"),
                _ => unreachable!("`Shared` has `get` and `set`"),
            });
        }
        // A ray traced through an `Accelerated` scene, by the GPU itself: a ray query.
        if let Some(method) = callee.name.strip_prefix("som::gpu::Accelerated::") {
            if !t.mir.ray_queries.contains(&t.entry) {
                return Err(Problem {
                    message: msg![code(format!("Accelerated::{method}")), " outside a GPU with ray queries"],
                    span: self.span.clone(),
                    label: "traced here".into(),
                    hint: Some(msg![
                        "only a shader's copy for a GPU that has ray queries traces one: ask with ",
                        code("@if GPU_SUPPORTS_RAY_QUERIES { … }"),
                        ", which ",
                        code("gpu::fragment_with_ray_queries"),
                        " compiles"
                    ]),
                });
            }
            let ret = callee.ret;
            let texts = (args.iter())
                .map(|op| self.operand(t, op))
                .collect::<Result<Vec<_>, _>>()?;
            let [scene, origin, dir, near, far] = &texts[..] else {
                unreachable!("a ray query takes the scene, an origin, a direction, and how near and far")
            };
            let helper = match method {
                "nearest" => t.ray_nearest(scene, ret),
                "any" => Ok(t.ray_any(scene)),
                other => unreachable!("`Accelerated` has no method `{other}` the GPU runs"),
            };
            let helper = helper.map_err(|no| self.no_gpu(no, None))?;
            return Ok(format!("{helper}({origin}, {dir}, {near}, {far})"));
        }
        // An `Atomic`'s item read or changed, whole: WGSL's atomic functions on its element.
        if let Some(method) = callee.name.strip_prefix("som::gpu::Atomic::")
            && let Some(method) = method.split('<').next()
            && method != "plain"
        {
            let texts = (args.iter())
                .map(|op| self.operand(t, op))
                .collect::<Result<Vec<_>, _>>()?;
            let builtin = match method {
                "get" => "atomicLoad",
                "set" => "atomicStore",
                "add" => "atomicAdd",
                "sub" => "atomicSub",
                "min" => "atomicMin",
                "max" => "atomicMax",
                "and_bits" => "atomicAnd",
                "or_bits" => "atomicOr",
                "xor_bits" => "atomicXor",
                "exchange" => "atomicExchange",
                other => unreachable!("`Atomic` has no method `{other}` the GPU runs"),
            };
            let (atomic, index, rest) = match &texts[..] {
                [atomic, index, rest @ ..] => (atomic, index, rest),
                _ => unreachable!("an `Atomic`'s method takes it and an index"),
            };
            // Floats, held as their bits.
            if t.atomics.get(atomic).is_some_and(|e| e == "f32") {
                let value = rest.first().map(|v| format!("bitcast<u32>({v})"));
                return Ok(match (method, value) {
                    ("get", _) => format!("bitcast<f32>(atomicLoad(&{atomic}[{index}]))"),
                    ("set", Some(v)) => format!("atomicStore(&{atomic}[{index}], {v})"),
                    ("exchange", Some(v)) => {
                        format!("bitcast<f32>(atomicExchange(&{atomic}[{index}], {v}))")
                    }
                    ("add" | "sub" | "min" | "max", Some(_)) => {
                        let helper = t.float_atomic(atomic, method);
                        format!("{helper}({index}, {})", rest[0])
                    }
                    _ => {
                        return Err(Problem {
                            message: msg![code(method), " of a float ", code("Atomic")],
                            span: self.span.clone(),
                            label: "its bits aren't a number's".into(),
                            hint: Some("a float's atomics add, take away, keep the smaller or larger, and swap".into()),
                        });
                    }
                });
            }
            let mut call = format!("{builtin}(&{atomic}[{index}]");
            for value in rest {
                call.push_str(&format!(", {value}"));
            }
            call.push(')');
            return Ok(call);
        }
        // A `Scattered` buffer's item made a value: by the function storing its type there.
        if callee.name.starts_with("som::gpu::Scattered::set<") {
            let texts = (args.iter())
                .map(|op| self.operand(t, op))
                .collect::<Result<Vec<_>, _>>()?;
            let [buffer, index, value] = &texts[..] else {
                unreachable!("`set` takes the buffer, an index and the value")
            };
            let item = callee.params[2];
            return (t.buffer_set(item, buffer, index, value)).map_err(|no| self.no_gpu(no, None));
        }
        if callee.name.starts_with("som::gpu::Buffer::get<")
            || callee.name.starts_with("som::gpu::Synced::get<")
            || callee.name.starts_with("som::gpu::Scattered::get<")
        {
            let ret = callee.ret;
            let texts = (args.iter())
                .map(|op| self.operand(t, op))
                .collect::<Result<Vec<_>, _>>()?;
            let [buffer, index] = &texts[..] else {
                unreachable!("`get` takes the buffer and an index")
            };
            return (t.buffer_get(ret, buffer, index)).map_err(|no| {
                let what = msg![code("get(…)"), " gives a ", t.ty_part(ret)];
                self.no_gpu(no, Some(what))
            });
        }
        // The item at an index, or past the end the last: kept within the buffer by a `min`,
        // not a branch, so the read isn't held back behind a comparison. A buffer holds one
        // item at least, as the graphics library makes it.
        if callee.name.starts_with("som::gpu::Buffer::clamped<")
            || callee.name.starts_with("som::gpu::Scattered::clamped<")
        {
            let ret = callee.ret;
            let texts = (args.iter())
                .map(|op| self.operand(t, op))
                .collect::<Result<Vec<_>, _>>()?;
            let [buffer, index] = &texts[..] else {
                unreachable!("`clamped` takes the buffer and an index")
            };
            let units = t.units(ret, buffer).map_err(|no| self.no_gpu(no, None))?;
            let index = format!("min({index}, arrayLength(&{buffer}) / {units}u - 1u)");
            return (t.buffer_get(ret, buffer, &index)).map_err(|no| {
                let what = msg![code("clamped(…)"), " gives a ", t.ty_part(ret)];
                self.no_gpu(no, Some(what))
            });
        }
        let on_gpu =|t: &mut Translator, ty: TypeId| -> Result<(), NoGpu> {
            let ty = match t.mir.types.get(ty) {
                Ty::Ref { to, .. } => *to,
                _ => ty,
            };
            t.ty(ty).map(|_| ())
        };
        // A buffer, image or `Atomic` given by a `&` to the one captured isn't passed: the
        // function's copy for it reads it where it's bound, as for a texture.
        for (op, &param) in args.iter().zip(&callee.params) {
            if builtin.is_some() || !t.is_handle(param) {
                continue;
            }
            let bound = matches!(op, Operand::Copy(place) | Operand::Move(place)
                if self.bound_path(t, place).is_some());
            if !bound {
                return Err(Problem {
                    message: msg![
                        code(format!("{name}(…)")),
                        " is given a buffer that isn't one captured"
                    ],
                    span: self.span.clone(),
                    label: msg![code(format!("{name}(…)")), " is called here"],
                    hint: Some(msg![
                        "give it the buffer the kernel or shader captures, ",
                        code("&cells")
                    ]),
                });
            }
        }
        let typed: Vec<TypeId> = (callee.params.iter().copied())
            .filter(|&p| builtin.is_some() || !t.is_handle(p))
            .collect();
        for param in typed {
            on_gpu(t, param).map_err(|no| {
                let what = msg![code(format!("{name}(…)")), " takes a ", t.ty_part(param)];
                self.no_gpu(no, Some(what))
            })?;
        }
        if matches!(t.mir.types.get(callee.ret), Ty::Ref { .. }) {
            return Err(Problem {
                message: msg!["a shader can't use the reference ", code(&name), " returns"],
                span: self.span.clone(),
                label: msg![code(format!("{name}(…)")), " is called here"],
                hint: Some("on the GPU, references only go into calls: return a copy".into()),
            });
        }
        on_gpu(t, callee.ret).map_err(|no| {
            let what = msg![
                code(format!("{name}(…)")),
                " returns a ",
                t.ty_part(callee.ret)
            ];
            self.no_gpu(no, Some(what))
        })?;

        let given: Vec<Operand> = (args.iter())
            .zip(&callee.params)
            .filter(|(_, p)| !t.is_unit(**p))
            .map(|(op, _)| op.clone())
            .collect();
        let mut texts = Vec::new();
        let params: Vec<TypeId> = (callee.params.iter().copied())
            .filter(|&p| !t.is_unit(p))
            .collect();
        for (op, param) in given.iter().zip(params) {
            // A captured buffer: bound below, not passed.
            if builtin.is_none() && t.is_handle(param) {
                texts.push(String::new());
                continue;
            }
            let text = self.operand(t, op)?;
            // `&mut` parameters are pointers: given the place's address.
            let pointer = matches!(t.mir.types.get(param), Ty::Ref { mutable: true, .. });
            texts.push(match pointer {
                true => format!("&{text}"),
                false => text,
            });
        }
        Ok(match builtin {
            Some(builtin) => wgsl_builtin(&builtin, &texts),
            None => match vector_op(t, func, &texts) {
                Some(native) => native,
                None if let Some(native) =
                    matrix_op(t, func, &texts).map_err(|no| self.no_gpu(no, None))? =>
                {
                    native
                }
                None => {
                    // A `&` to part of the uniforms isn't passed: the copy of the function
                    // given it reads it where it is.
                    let mut bound = Bound::new();
                    let mut passed = Vec::new();
                    let mut texts = texts.into_iter();
                    for (i, (op, &param)) in args.iter().zip(&callee.params).enumerate() {
                        if t.is_unit(param) {
                            continue;
                        }
                        let text = texts.next().expect("one for each parameter");
                        let lent = matches!(t.mir.types.get(param), Ty::Ref { mutable: false, .. });
                        let path = match op {
                            Operand::Copy(place) | Operand::Move(place) if lent => {
                                self.bound_path(t, place)
                            }
                            _ => None,
                        };
                        match path {
                            Some(path) => bound.push((i, path)),
                            None => passed.push(text),
                        }
                    }
                    t.reach(self.func, func, bound.clone(), &self.span);
                    format!("{}({})", t.func_name(func, &bound), passed.join(", "))
                }
            },
        })
    }
}

/// A call of the standard library's `Vector` operations, as WGSL's own: `a + b`, `v * 2.0`,
/// `v.xy`, `length(v)`. `None` for any other function.
fn vector_op(t: &Translator, func: FuncId, args: &[String]) -> Option<String> {
    let callee = &t.mir.funcs[func];
    if callee.name == "som::data::vec2i" {
        return Some(format!("vec2<i32>({})", args.join(", ")));
    }
    // `rgb(r, g, b)`, `rgba(colour, a)`, `uv(u, v)`: vectors, as WGSL's constructors make them.
    // `rgb(0xff8800)` takes its bytes apart, as std does.
    let made = match (callee.name.as_str(), args.len()) {
        ("som::data::rgb", 3) => Some(3),
        ("som::data::rgba", 4 | 2) => Some(4),
        ("som::data::uv", 2) => Some(2),
        _ => None,
    };
    if let Some(n) = made {
        return Some(format!("{}({})", Scalar::Float.vector(n), args.join(", ")));
    }
    // `vec4(rgb, 1.0)`: WGSL's constructors take the same.
    for n in 2..=4 {
        if callee.name == format!("som::data::vec{n}") {
            let ty = Scalar::Float.vector(n);
            return Some(format!("{ty}({})", args.join(", ")));
        }
    }
    // `0.5 * v`, `1.0 - v`: a number and a vector, WGSL's own operators too.
    let number_op = [
        ("multiply", "*"),
        ("add", "+"),
        ("subtract", "-"),
        ("divide", "/"),
    ]
    .into_iter()
    .find(|(name, _)| callee.name.starts_with(&format!("som::data::f32::{name}<")));
    if let Some((_, symbol)) = number_op
        && let [a, b] = args
        && callee.params.get(1).is_some_and(|&p| {
            let of = match t.mir.types.get(p) {
                Ty::Ref { to, .. } => *to,
                _ => p,
            };
            t.vector(of).is_some()
        })
    {
        return Some(format!("({a} {symbol} {b})"));
    }
    let rest = callee.name.strip_prefix("som::data::Vector::")?;
    let op = rest.split('<').next()?;
    let first = *callee.params.first()?;
    let of = match t.mir.types.get(first) {
        Ty::Ref { to, .. } => *to,
        _ => first,
    };
    // `Vector::new`'s argument is the array, which is already the vector.
    if op == "new" {
        return t.native_vector(of).map(|_| args[0].clone());
    }
    let (scalar, n) = t.vector(of)?;
    let a = args.first()?;
    Some(match (op, &args[1..]) {
        ("add", [b]) => format!("({a} + {b})"),
        ("subtract", [b]) => format!("({a} - {b})"),
        ("multiply", [b]) => format!("({a} * {b})"),
        ("divide", [b]) => format!("({a} / {b})"),
        // `x`, `zyx`, `bgr`: WGSL's own swizzle, which std's props are named as.
        (op, []) if is_swizzle(op) => format!("{a}.{op}"),
        ("u", []) => format!("{a}.x"),
        ("v", []) => format!("{a}.y"),
        ("magnitude" | "length", []) => format!("length({a})"),
        ("normalized", []) => format!("normalize({a})"),
        ("abs" | "sign" | "sqrt" | "floor" | "ceil" | "fract" | "exp" | "sin" | "cos" | "round", []) => {
            format!("{op}({a})")
        }
        // WGSL's `pow` takes a power of the vector's own type.
        ("pow", [power]) => format!("pow({a}, {}({power}))", scalar.vector(n)),
        ("min_component" | "max_component", []) => {
            let which = if op == "min_component" { "min" } else { "max" };
            let mut text = format!("{a}.x");
            for c in ["y", "z", "w"].into_iter().take(n as usize - 1) {
                text = format!("{which}({text}, {a}.{c})");
            }
            text
        }
        ("negate", []) => format!("(-{a})"),
        ("dot" | "cross", [b]) => format!("{op}({a}, {b})"),
        // A number or a vector: WGSL's takes the vector's own type, which spreads a number.
        ("min" | "max", [b]) => format!("{op}({a}, {}({b}))", scalar.vector(n)),
        ("mix", [b, c]) => format!("mix({a}, {b}, {c})"),
        // WGSL's `step` takes the edge first, and of the vector's own type.
        ("step", [edge]) => format!("step({}({edge}), {a})", scalar.vector(n)),
        // WGSL's `clamp` takes bounds of the vector's own type.
        ("clamp", [low, high]) => {
            let ty = scalar.vector(n);
            format!("clamp({a}, {ty}({low}), {ty}({high}))")
        }
        _ => return None,
    })
}

/// A call of the standard library's `Matrix` operations, as WGSL's own matrices: `m * v` is
/// `som_data_Matrix_4_4_native(m) * v`, with no loop going round the columns. A `Matrix` stays a struct of
/// its columns, as buffers and uniforms lay it out, and is made WGSL's `matCxR<f32>` and back
/// around each operation. `None` for any other function.
fn matrix_op(t: &mut Translator, func: FuncId, args: &[String]) -> Result<Option<String>, NoGpu> {
    let mir = t.mir;
    let callee = &mir.funcs[func];
    let Some(rest) = callee.name.strip_prefix("som::data::Matrix::") else {
        return Ok(None);
    };
    let op = rest.split('<').next().unwrap_or_default();
    let of = |ty: TypeId| match mir.types.get(ty) {
        Ty::Ref { to, .. } => *to,
        _ => ty,
    };
    let (Some(&first), Some(a)) = (callee.params.first(), args.first()) else {
        return Ok(None);
    };
    let first = of(first);
    if t.matrix(first).is_none() {
        return Ok(None);
    }
    let native = |t: &mut Translator, ty: TypeId, m: &str| {
        Ok::<_, NoGpu>(format!("{}({m})", t.matrix_fns(ty)?.0))
    };
    let back = |t: &mut Translator, text: String| {
        Ok::<_, NoGpu>(format!("{}({text})", t.matrix_fns(callee.ret)?.1))
    };
    let mine = native(t, first, a)?;
    let other = callee.params.get(1).map(|&p| of(p));
    Ok(Some(match (op, args.get(1), other) {
        ("multiply", Some(b), Some(by)) if t.vector(by).is_some() => format!("({mine} * {b})"),
        ("multiply" | "add" | "subtract", Some(b), Some(by)) if t.matrix(by).is_some() => {
            let symbol = match op {
                "multiply" => "*",
                "add" => "+",
                _ => "-",
            };
            let theirs = native(t, by, b)?;
            back(t, format!("{mine} {symbol} {theirs}"))?
        }
        ("multiply", Some(b), _) => back(t, format!("{mine} * {b}"))?,
        ("transposed", None, _) => back(t, format!("transpose({mine})"))?,
        _ => return Ok(None),
    }))
}

/// Whether `name` is one to four of `xyzw`, or of `rgba`: a swizzle WGSL has.
fn is_swizzle(name: &str) -> bool {
    (1..=4).contains(&name.len())
        && ["xyzw", "rgba"]
            .iter()
            .any(|set| name.chars().all(|c| set.contains(c)))
}

/// WGSL's built-in function `name`, from `som::wgsl`'s `extern "wgsl"`, called with `args`. The texture
/// functions take what `som::gpu` gives them, without the sampler.
fn wgsl_builtin(name: &str, args: &[String]) -> String {
    let all = args.join(", ");
    match (name, args) {
        // Sampled at its full size: `textureSample` can't be inside a branch.
        ("textureSample", [texture, uv]) => {
            format!("textureSampleLevel({texture}, {SAMPLER}, {uv}, 0.0)")
        }
        // Smoothed, between mipmap levels as far across as a pixel is: the level is judged from
        // the pixels beside it, so every pixel of a triangle has to get here (see `diagnostic`
        // in `translate`).
        ("textureSampleSmooth", [texture, uv]) => {
            format!("textureSample({texture}, {SAMPLER_SMOOTH}, {uv})")
        }
        ("textureSampleLod", [texture, uv, lod]) => {
            format!("textureSampleLevel({texture}, {SAMPLER_SMOOTH}, {uv}, {lod})")
        }
        // Smoothed, at the level the change across and down the screen it's given asks for.
        ("textureSampleGrad", [texture, uv, ddx, ddy]) => {
            format!("textureSampleGrad({texture}, {SAMPLER_SMOOTH}, {uv}, {ddx}, {ddy})")
        }
        // A layer of a texture of layers, as a texture is sampled: at its full size, smoothed (in a
        // fragment shader), or at a level of its mipmaps.
        ("textureSampleArray", [texture, uv, layer]) => {
            format!("textureSampleLevel({texture}, {SAMPLER}, {uv}, {layer}, 0.0)")
        }
        ("textureSampleArraySmooth", [texture, uv, layer]) => {
            format!("textureSample({texture}, {SAMPLER_SMOOTH}, {uv}, {layer})")
        }
        ("textureSampleArrayLod", [texture, uv, layer, lod]) => {
            format!("textureSampleLevel({texture}, {SAMPLER_SMOOTH}, {uv}, {layer}, {lod})")
        }
        ("textureSampleArrayGrad", [texture, uv, layer, ddx, ddy]) => {
            format!("textureSampleGrad({texture}, {SAMPLER_SMOOTH}, {uv}, {layer}, {ddx}, {ddy})")
        }
        // A cube, looked at from its middle along a direction.
        ("textureSampleCube", [texture, dir]) => {
            format!("textureSampleLevel({texture}, {SAMPLER}, {dir}, 0.0)")
        }
        ("textureSampleCubeSmooth", [texture, dir]) => {
            format!("textureSample({texture}, {SAMPLER_SMOOTH}, {dir})")
        }
        ("textureSampleCubeLod", [texture, dir, lod]) => {
            format!("textureSampleLevel({texture}, {SAMPLER_SMOOTH}, {dir}, {lod})")
        }
        // A volume: its nearest cell, or blended between the eight nearest, at its one level.
        ("textureSampleVolume", [texture, uvw]) => {
            format!("textureSampleLevel({texture}, {SAMPLER}, {uvw}, 0.0)")
        }
        ("textureSampleVolumeSmooth", [texture, uvw]) => {
            format!("textureSampleLevel({texture}, {SAMPLER_SMOOTH}, {uvw}, 0.0)")
        }
        // A cell kept within it, the GPU's own bounds checks being off.
        ("textureLoadVolume", [texture, at]) => {
            let size = format!("vec3<i32>(textureDimensions({texture}))");
            format!("textureLoad({texture}, clamp(vec3<i32>({at}[0], {at}[1], {at}[2]), vec3<i32>(0), {size} - 1), 0)")
        }
        ("textureStoreVolume", [texture, at, value]) => {
            format!("textureStore({texture}, vec3<i32>({at}[0], {at}[1], {at}[2]), {value})")
        }
        ("textureDimensionsVolume", [texture]) => {
            format!("vec3<i32>(textureDimensions({texture}))")
        }
        // How much of the light reaches, where a depth map says what's nearer the light than a
        // point `reference` away from it: the four depths nearest compared and blended. At any
        // level, so it can be in a branch.
        ("textureSampleCompare", [texture, uv, layer, reference]) => {
            format!("textureSampleCompareLevel({texture}, {SAMPLER_COMPARE}, {uv}, {layer}, {reference})")
        }
        // A depth map's depth at a pixel of a layer, both kept within it.
        ("textureLoadDepth", [texture, at, layer]) => {
            let size = format!("vec2<i32>(textureDimensions({texture}))");
            let layer = format!("clamp({layer}, 0, i32(textureNumLayers({texture})) - 1)");
            format!(
                "textureLoad({texture}, clamp(vec2<i32>({at}[0], {at}[1]), vec2<i32>(0), {size} - 1), {layer}, 0)"
            )
        }
        // Its level and position kept within the texture, the GPU's own bounds checks being off:
        // past an edge, the texel at it.
        ("textureLoad" | "textureLoadSint" | "textureLoadUint", [texture, at, lod]) => {
            // Level 0, which nearly every read is, is always there: only its size is asked.
            let (lod, size) = if lod.as_str() == "0" {
                ("0".to_string(), format!("vec2<i32>(textureDimensions({texture}))"))
            } else {
                let lod = format!("clamp({lod}, 0, i32(textureNumLevels({texture})) - 1)");
                let size = format!("vec2<i32>(textureDimensions({texture}, {lod}))");
                (lod, size)
            };
            format!(
                "textureLoad({texture}, clamp(vec2<i32>({at}[0], {at}[1]), vec2<i32>(0), {size} - 1), {lod})"
            )
        }
        ("textureDimensionsWritten", [texture]) => {
            format!("vec2<i32>(textureDimensions({texture}))")
        }
        ("textureStore", [texture, at, value]) => {
            format!("textureStore({texture}, vec2<i32>({at}[0], {at}[1]), {value})")
        }
        ("textureDimensions", [texture, lod]) => {
            format!("vec2<i32>(textureDimensions({texture}, {lod}))")
        }
        (name, _) => format!("{name}({all})"),
    }
}

/// The sampler a texture is sampled with, by `sample`: the nearest pixel, the edge's past it.
pub(crate) const SAMPLER: &str = "som_sampler";

/// The sampler a depth map is compared with: it says how much of the light reaches, not a depth.
pub(crate) const SAMPLER_COMPARE: &str = "som_sampler_compare";

/// The sampler `sample_smooth` and `sample_lod` use: blended between pixels and mipmap levels,
/// the texture repeating past its edges.
pub(crate) const SAMPLER_SMOOTH: &str = "som_sampler_smooth";

/// Local `name` of type `ty`, declared at the top of a function.
fn declare(name: &str, ty: &str) -> String {
    format!("    var {name}: {ty};")
}

fn binary(op: BinOp, scalar: Option<Scalar>, a: &str, b: &str) -> String {
    // WGSL's integers wrap, and a shader can't stop: a plain `+` wraps there, as `+%` does.
    if op.overflow() == Some(som_mir::Overflow::Saturate) {
        return saturating(op.plain(), scalar, a, b);
    }
    let symbol = match (op.plain(), scalar) {
        (BinOp::Add, _) => "+",
        (BinOp::Subtract, _) => "-",
        (BinOp::Multiply, _) => "*",
        (BinOp::Divide, _) => "/",
        // C's remainder, its sign what's divided's: WGSL's own, for floats too.
        (BinOp::Modulo, _) => "%",
        (BinOp::LessThan, _) => "<",
        (BinOp::GreaterThan, _) => ">",
        (BinOp::LessThanOrEqual, _) => "<=",
        (BinOp::GreaterThanOrEqual, _) => ">=",
        (BinOp::Equals, _) => "==",
        (BinOp::NotEquals, _) => "!=",
        (BinOp::And, _) | (BinOp::BitAnd, Some(Scalar::Bool)) => "&&",
        (BinOp::Or, _) | (BinOp::BitOr, Some(Scalar::Bool)) => "||",
        (BinOp::BitXor, Some(Scalar::Bool)) => "!=",
        (BinOp::BitAnd, _) => "&",
        (BinOp::BitOr, _) => "|",
        (BinOp::BitXor, _) => "^",
        (BinOp::ShiftLeft, _) => "<<",
        (BinOp::ShiftRight, _) => ">>",
        _ => unreachable!("`plain` gives a plain operator"),
    };
    format!("({a} {symbol} {b})")
}

/// `a +| b`, `a -| b` or `a *| b` of WGSL's `i32` or `u32`: worked out wrapping, then put at the
/// end it went past, where it did.
fn saturating(op: BinOp, scalar: Option<Scalar>, a: &str, b: &str) -> String {
    let wrapped = binary(op, scalar, a, b);
    let s = &wrapped;
    match (op, scalar) {
        (BinOp::Add, Some(Scalar::Uint)) => format!("select({s}, 0xffffffffu, {s} < {a})"),
        (BinOp::Subtract, Some(Scalar::Uint)) => format!("select({s}, 0u, {b} > {a})"),
        (BinOp::Multiply, Some(Scalar::Uint)) => {
            format!("select({s}, 0xffffffffu, {a} != 0u && {s} / {a} != {b})")
        }
        // Past an end where both have the sign the answer doesn't.
        (BinOp::Add, _) => format!(
            "select({s}, select(i32(-2147483648), 2147483647, {a} > 0), (({a} ^ {s}) & ({b} ^ {s})) < 0)"
        ),
        (BinOp::Subtract, _) => format!(
            "select({s}, select(i32(-2147483648), 2147483647, {a} >= 0), (({a} ^ {b}) & ({a} ^ {s})) < 0)"
        ),
        _ => format!(
            "select({s}, select(i32(-2147483648), 2147483647, ({a} < 0) == ({b} < 0)), {a} != 0 && ({s} / {a} != {b} || ({a} == -1 && {b} == i32(-2147483648))))"
        ),
    }
}

/// The path of field `index` of `ty`, the part of the uniforms at `path`.
fn child_path(t: &Translator, path: &str, ty: TypeId, index: usize) -> String {
    let Ty::Struct(def, args) = t.mir.types.get(ty) else {
        unreachable!("a struct among the uniforms")
    };
    let name = &t.mir.struct_def(*def, args).fields[index].0;
    match path.is_empty() {
        true => name.clone(),
        false => format!("{path}.{name}"),
    }
}
