//! `@if WINDOWS { … }`, or `@if OS == Os::Windows { … }`: code for only some systems.
//!
//! The system a program is built for is known while loading, so these are decided before
//! names are resolved: the branch for other systems isn't resolved, checked or compiled,
//! and can name what only exists there, like `c::_putenv_s`. Every C library function is
//! still checked against each system its code is for, so `c::fork` outside such an `@if`
//! is an error on any system.
//!
//! `@if GPU { … }`: code for shaders. The GPU is a system too, but it's not decided while
//! loading: a shader is compiled for the GPU and, as an ordinary function, for the CPU, in
//! the same build. Both branches of `@if GPU` are resolved and checked, and lowering takes
//! the one for each copy. WGSL's built-ins (`extern "wgsl"`, in `som::wgsl`) are only on the GPU, C's only on the
//! others; on the GPU, an `@if` on the system takes the target's branch.

use som_ast::{Ast, BinOp, Child, Expr, Func, Id, Item, Path, Stmt, Visibility};
use som_base::message::{self as m, Message};
use som_base::{Diagnostic, Label, Source, Span, msg};
use som_resolve::{DefKind, Names};
use std::collections::{HashMap, HashSet};
use std::path::Path as FilePath;
use std::sync::{Arc, OnceLock};

use crate::toolchain::{self, Os, Target};

/// `som::OS`, the system the program is compiled for, written into the standard library's
/// root module for each build.
const OS_CONST: &str = "OS";
const OS_ENUM: &str = "Os";

/// The source of `som::OS` and `som::Os` for `target`.
pub fn target_source(target: &Target) -> Source {
    let variants: Vec<&str> = Os::ALL.iter().map(|os| os.variant()).collect();
    let mut text = format!(
        "/// The systems a program can be compiled for.\n\
         pub enum {OS_ENUM} {{ {} }}\n\n\
         /// The system this program is compiled for.\n\
         pub @const {OS_CONST}: {OS_ENUM} = {OS_ENUM}::{};\n",
        variants.join(", "),
        target.os().variant(),
    );
    for os in Os::ALL {
        text.push_str(&format!(
            "\n/// Whether this program is compiled for {}.\npub @const {}: bool = {};\n",
            os.name(),
            os.constant(),
            os == target.os(),
        ));
    }
    text.push_str(&format!(
        "\n/// Whether this code is compiled for the GPU: in a shader, or what one calls. Ask it \
         with `@if {gpu} {{ … }}`, whose branches are both checked.\npub @const {gpu}: bool = false;\n",
        gpu = som_lang::GPU_CONST,
    ));
    text.push_str(&format!(
        "\n/// Whether the program is built with `--profile`, timing it. Ask it with \
         `@if {profiling} {{ … }}`, whose branches are both checked, so code only there costs \
         nothing otherwise.\npub @const {profiling}: bool = false;\n",
        profiling = som_lang::PROFILING_CONST,
    ));
    text.push_str(&format!(
        "\n/// Whether this code is compiled for a GPU that traces rays itself, with WGSL's ray \
         queries: only ever in a shader's copy for one (`gpu::fragment_with_ray_queries`). Ask it \
         with `@if {rays} {{ … }}`, whose branches are both checked; the other branch is every \
         other copy's, the CPU's too.\npub @const {rays}: bool = false;\n",
        rays = som_lang::GPU_SUPPORTS_RAY_QUERIES_CONST,
    ));
    Source::from_raw_at(text, "<target>")
}

/// Some of the systems, as a set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Systems(u8);

impl Systems {
    /// The systems a program is compiled for: every OS.
    pub const OSES: Systems = Systems((1 << Os::ALL.len()) - 1);
    /// Where shaders run.
    pub const GPU: Systems = Systems(1 << Os::ALL.len());
    pub const ALL: Systems = Systems(Systems::OSES.0 | Systems::GPU.0);
    const NONE: Systems = Systems(0);

    fn of(os: Os) -> Systems {
        Systems(1 << Os::ALL.iter().position(|&o| o == os).expect("one of all"))
    }

    pub fn contains(self, os: Os) -> bool {
        self.0 & Systems::of(os).0 != 0
    }

    fn has(self, other: Systems) -> bool {
        self.0 & other.0 == other.0
    }

    /// Each system in it, alone.
    fn each(self) -> impl Iterator<Item = Systems> {
        (Os::ALL.into_iter().map(Systems::of))
            .chain(std::iter::once(Systems::GPU))
            .filter(move |&one| self.has(one))
    }

    fn and(self, other: Systems) -> Systems {
        Systems(self.0 & other.0)
    }

    fn or(self, other: Systems) -> Systems {
        Systems(self.0 | other.0)
    }

    fn not(self) -> Systems {
        Systems(!self.0 & Systems::ALL.0)
    }

    fn without(self, other: Systems) -> Systems {
        self.and(other.not())
    }

    fn is_empty(self) -> bool {
        self.0 == 0
    }

    fn oses(self) -> impl Iterator<Item = Os> {
        Os::ALL.into_iter().filter(move |&os| self.contains(os))
    }

    /// `linux and windows`, `the GPU`.
    fn names(self) -> Message {
        let mut parts: Vec<m::Part> = self.oses().map(|os| m::code(os.name())).collect();
        if self.has(Systems::GPU) {
            parts.push("the GPU".into());
        }
        Message::list(parts, " and ")
    }

    /// The condition that holds on exactly these: `!WINDOWS`, `LINUX or MACOS`, with
    /// `som::` where it's not the standard library's own.
    fn condition(self, in_std: bool) -> String {
        let som = if in_std { "" } else { "som::" };
        let gpu = som_lang::GPU_CONST;
        if self == Systems::GPU {
            return format!("{som}{gpu}");
        }
        if self.has(Systems::OSES) {
            return format!("!{som}{gpu}");
        }
        let this = self.and(Systems::OSES);
        let (not, oses) = match this.not().and(Systems::OSES).oses().count() {
            1 => ("!", this.not().and(Systems::OSES)),
            _ => ("", this),
        };
        let parts: Vec<String> = (oses.oses())
            .map(|os| format!("{not}{som}{}", os.constant()))
            .collect();
        parts.join(if not.is_empty() { " or " } else { " and " })
    }
}

/// The systems `condition` holds on, if it only asks which system it is.
fn systems_of(ast: &Ast, condition: Id<Expr>) -> Option<Systems> {
    match &ast.exprs[condition] {
        Expr::Not(inner) => Some(systems_of(ast, *inner)?.not()),
        Expr::Var(path) => {
            let os = Os::ALL
                .into_iter()
                .find(|os| in_som(path) == [os.constant()])?;
            Some(Systems::of(os))
        }
        Expr::Binary { op, lhs, rhs } => {
            let (lhs, rhs) = (*lhs, *rhs);
            match op {
                BinOp::And => Some(systems_of(ast, lhs)?.and(systems_of(ast, rhs)?)),
                BinOp::Or => Some(systems_of(ast, lhs)?.or(systems_of(ast, rhs)?)),
                BinOp::Equals | BinOp::NotEquals => {
                    let os = (os_variant(ast, rhs).filter(|_| is_os_const(ast, lhs)))
                        .or_else(|| os_variant(ast, lhs).filter(|_| is_os_const(ast, rhs)))?;
                    let on = Systems::of(os);
                    Some(if *op == BinOp::Equals { on } else { on.not() })
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// For `@if GPU` and `@if !GPU`: whether the first branch is the GPU's.
fn gpu_condition(ast: &Ast, condition: Id<Expr>) -> Option<bool> {
    match &ast.exprs[condition] {
        Expr::Not(inner) => Some(!gpu_condition(ast, *inner)?),
        Expr::Var(path) => (in_som(path) == [som_lang::GPU_CONST]).then_some(true),
        _ => None,
    }
}

/// For `@if PROFILING` and `@if !PROFILING`: whether the first branch is `--profile`'s.
fn profiling_condition(ast: &Ast, condition: Id<Expr>) -> Option<bool> {
    match &ast.exprs[condition] {
        Expr::Not(inner) => Some(!profiling_condition(ast, *inner)?),
        Expr::Var(path) => (in_som(path) == [som_lang::PROFILING_CONST]).then_some(true),
        _ => None,
    }
}

/// For `@if GPU_SUPPORTS_RAY_QUERIES` and its `!`: whether the first branch is the one for a
/// GPU with ray queries.
fn ray_query_condition(ast: &Ast, condition: Id<Expr>) -> Option<bool> {
    match &ast.exprs[condition] {
        Expr::Not(inner) => Some(!ray_query_condition(ast, *inner)?),
        Expr::Var(path) => {
            (in_som(path) == [som_lang::GPU_SUPPORTS_RAY_QUERIES_CONST]).then_some(true)
        }
        _ => None,
    }
}

/// The names of a path, without the `som::` in front.
fn in_som(path: &Path) -> Vec<&str> {
    let names: Vec<&str> = path.segments.iter().map(|s| &*s.name).collect();
    match names.split_first() {
        Some((&first, rest)) if first == som_lang::PRELUDE_MODULE => rest.to_vec(),
        _ => names,
    }
}

/// `OS` or `som::OS`.
fn is_os_const(ast: &Ast, expr: Id<Expr>) -> bool {
    matches!(&ast.exprs[expr], Expr::Var(path) if in_som(path) == [OS_CONST])
}

/// The system `Os::Windows` or `som::Os::Windows` names.
fn os_variant(ast: &Ast, expr: Id<Expr>) -> Option<Os> {
    let Expr::Var(path) = &ast.exprs[expr] else {
        return None;
    };
    let [ty, variant] = in_som(path)[..] else {
        return None;
    };
    (ty == OS_ENUM)
        .then(|| Os::ALL.into_iter().find(|os| variant == os.variant()))
        .flatten()
}

/// Whether a top-level `@if`'s condition holds on `os`: `None` if it asks anything else.
pub fn system_condition(os: Os) -> som_ast::SystemCondition {
    Arc::new(move |ast, condition| Some(systems_of(ast, condition)?.contains(os)))
}

/// Decides each statement `@if` that only asks which system it is, for `os`: the branch
/// for other systems is left out of resolving and everything after.
pub fn decide(ast: &mut Ast, os: Os) {
    let gpu_ifs: Vec<(Id<Stmt>, bool)> = (ast.stmts.iter())
        .filter_map(|(id, stmt)| match stmt {
            Stmt::If { condition, .. } if ast.settled.contains(&id) => {
                Some((id, gpu_condition(ast, *condition)?))
            }
            _ => None,
        })
        .collect();
    ast.gpu_ifs.extend(gpu_ifs);
    let profiling_ifs: Vec<(Id<Stmt>, bool)> = (ast.stmts.iter())
        .filter_map(|(id, stmt)| match stmt {
            Stmt::If { condition, .. } if ast.settled.contains(&id) => {
                Some((id, profiling_condition(ast, *condition)?))
            }
            _ => None,
        })
        .collect();
    ast.profiling_ifs.extend(profiling_ifs);
    let ray_query_ifs: Vec<(Id<Stmt>, bool)> = (ast.stmts.iter())
        .filter_map(|(id, stmt)| match stmt {
            Stmt::If { condition, .. } if ast.settled.contains(&id) => {
                Some((id, ray_query_condition(ast, *condition)?))
            }
            _ => None,
        })
        .collect();
    ast.ray_query_ifs.extend(ray_query_ifs);
    let decided: Vec<(Id<Stmt>, bool)> = (ast.stmts.iter())
        .filter_map(|(id, stmt)| match stmt {
            Stmt::If { condition, .. } if ast.settled.contains(&id) => {
                Some((id, systems_of(ast, *condition)?.contains(os)))
            }
            _ => None,
        })
        .collect();
    ast.decided.extend(decided);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibcKind {
    Func,
    Struct,
    Const,
}

/// A name the C library has on some system.
#[derive(Debug)]
pub struct LibcDeclaration {
    pub name: String,
    pub kind: LibcKind,
    /// Its line in the first system's file that has it: `pub fn _getpid() -> i32;`.
    pub text: String,
    pub on: Systems,
}

/// What `std/c/<system>.som` declares, for every system, by name.
pub fn libc_declarations() -> &'static [LibcDeclaration] {
    static DECLARATIONS: OnceLock<Vec<LibcDeclaration>> = OnceLock::new();
    DECLARATIONS.get_or_init(|| {
        let mut all: Vec<LibcDeclaration> = Vec::new();
        let mut at: HashMap<String, usize> = HashMap::new();
        for os in Os::ALL {
            let Some(path) = libc_file(os) else { continue };
            let Ok(source) = Source::from_file(&path) else {
                continue;
            };
            let mut ast = Ast::default();
            let module = ast.add_module(som_lang::LIBC_MODULE, path.clone());
            let _ = som_parser::parse_file(Arc::new(source), &mut ast, module);
            let declared = (ast.funcs.iter().map(|(_, f)| (&f.name, LibcKind::Func)))
                .chain(ast.structs.iter().map(|(_, s)| (&s.name, LibcKind::Struct)))
                .chain(ast.consts.iter().map(|(_, c)| (&c.name, LibcKind::Const)));
            for (name, kind) in declared {
                let index = *at.entry(name.name.to_string()).or_insert_with(|| {
                    all.push(LibcDeclaration {
                        name: name.name.to_string(),
                        kind,
                        text: line_of(&name.span),
                        on: Systems::NONE,
                    });
                    all.len() - 1
                });
                all[index].on = all[index].on.or(Systems::of(os));
            }
        }
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    })
}

/// The line `span` starts on, trimmed.
fn line_of(span: &Span) -> String {
    let text = span.source.content();
    let start = text[..span.start_offset].rfind('\n').map_or(0, |i| i + 1);
    let end = text[span.start_offset..]
        .find('\n')
        .map_or(text.len(), |i| span.start_offset + i);
    text[start..end].trim().to_string()
}

fn libc_names() -> &'static HashMap<String, Systems> {
    static NAMES: OnceLock<HashMap<String, Systems>> = OnceLock::new();
    NAMES.get_or_init(|| {
        (libc_declarations().iter())
            .map(|d| (d.name.clone(), d.on))
            .collect()
    })
}

/// For a C library name not on every system, which it's on, to show with it:
/// `Only on `linux` and `macos`.`
pub fn availability_note(name: &str) -> Option<String> {
    let on = *libc_names().get(name)?;
    (on != Systems::OSES).then(|| format!("Only on {}.", on.names().plain()))
}

/// The short form, for beside a name in a list: `only linux, macos`.
pub fn availability_label(name: &str) -> Option<String> {
    let on = *libc_names().get(name)?;
    let names: Vec<&str> = on.oses().map(Os::name).collect();
    (on != Systems::OSES).then(|| format!("only {}", names.join(", ")))
}

/// Whether `span` is in one of the standard library's C library files.
pub fn in_libc(span: &Span) -> bool {
    is_libc_source(&span.source)
}

/// The files of `som::c` when compiling for `os`: its own, then each other system's with
/// what's already declared blanked out. So every system's names resolve anywhere, the
/// target's own declarations win, and [`infer`] works out where each use can run.
pub fn libc_sources(os: Os) -> Vec<Source> {
    let mut taken: HashSet<String> = HashSet::new();
    let mut sources = Vec::new();
    let others = Os::ALL.into_iter().filter(|&o| o != os);
    for system in std::iter::once(os).chain(others) {
        let Some(path) = libc_file(system) else {
            continue;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let source = Source::from_raw_at(text.as_str(), path.clone());
        let mut ast = Ast::default();
        let module = ast.add_module(som_lang::LIBC_MODULE, path.clone());
        let _ = som_parser::parse_file(Arc::new(source.clone()), &mut ast, module);
        let mut repeated = Vec::new();
        for (name, span) in declared(&ast, module) {
            if !taken.insert(name.to_string()) {
                repeated.push(span);
            }
        }
        if repeated.is_empty() {
            sources.push(source);
        } else {
            sources.push(Source::from_raw_at(blank(&text, &repeated), path));
        }
    }
    sources
}

/// The names `module` declares, and where.
fn declared(ast: &Ast, module: som_ast::ModuleId) -> Vec<(&str, Span)> {
    let mut out = Vec::new();
    for item in &ast.modules[module].items {
        match item {
            Item::Extern(block) => out.extend(
                (block.funcs.iter())
                    .map(|&f| (&*ast.funcs[f].name.name, ast.funcs.span(f).clone())),
            ),
            Item::Struct(id) => {
                out.push((&*ast.structs[*id].name.name, ast.structs.span(*id).clone()))
            }
            Item::Const(id) => {
                out.push((&*ast.consts[*id].name.name, ast.consts.span(*id).clone()))
            }
            _ => {}
        }
    }
    out
}

/// `text` with the whole lines of each span, and the doc comments, `@c_type` and `@weak` above
/// them, turned to spaces: lines and offsets stay where they were. An attribute laid out over
/// lines, `@c_type(` down to `)`, goes as a whole.
fn blank(text: &str, spans: &[Span]) -> String {
    let attribute = |line: &str| {
        line.starts_with(som_lang::Builtin::CType.name())
            || line.starts_with(som_lang::Builtin::Weak.name())
    };
    let line_above = |start: usize| text[..start - 1].rfind('\n').map_or(0, |i| i + 1);
    let mut bytes = text.as_bytes().to_vec();
    for span in spans {
        let mut start = text[..span.start_offset].rfind('\n').map_or(0, |i| i + 1);
        while start > 0 {
            let above = line_above(start);
            let line = text[above..start].trim_start();
            if line.starts_with("///") || attribute(line) {
                start = above;
                continue;
            }
            if line.trim_end() != ")" {
                break;
            }
            // The last line of one laid out over lines: up past its quoted lines to its first.
            let mut first = above;
            while first > 0 {
                first = line_above(first);
                if !text[first..].trim_start().starts_with('"') {
                    break;
                }
            }
            if !attribute(text[first..].trim_start()) {
                break;
            }
            start = first;
        }
        let end = span.start_offset + span.length;
        let end = text[end..].find('\n').map_or(text.len(), |i| end + i);
        for byte in &mut bytes[start..end] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
    }
    String::from_utf8(bytes).expect("only whole lines are blanked")
}

/// `std/c/<system>.som`.
pub fn libc_file(os: Os) -> Option<std::path::PathBuf> {
    let dir = crate::stdlib::root()?.join(toolchain::LIBC_BINDINGS_DIR);
    Some(dir.join(format!("{}.{}", os.name(), toolchain::SOURCE_EXTENSION)))
}

/// `c::fork` where it's compiled for a system without it.
#[derive(Debug)]
pub struct Unavailable {
    pub name: String,
    pub span: Span,
    /// The systems the code is for that don't have it.
    pub missing: Systems,
    /// Those that do: none for a name no system has.
    pub on: Systems,
    in_std: bool,
}

impl Unavailable {
    pub fn span(&self) -> &Span {
        &self.span
    }

    pub fn to_diagnostic(&self) -> Diagnostic {
        let name = format!("c::{}", self.name);
        if self.on.is_empty() {
            return Diagnostic::error(msg!["cannot find ", m::func(&name), " on any system"])
                .with_label(Label::primary(self.span.clone(), "not in the C library"));
        }
        Diagnostic::error(msg![
            m::func(&name),
            " doesn't exist on ",
            self.missing.names()
        ])
        .with_label(Label::primary(
            self.span.clone(),
            msg!["only on ", self.on.names()],
        ))
        .with_hint(msg![
            "use it inside ",
            m::code(format!("@if {} {{ … }}", self.on.condition(self.in_std))),
            ", with something else for the other systems"
        ])
    }
}

/// Which systems a program is checked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Checking {
    /// The one it's compiled for: what it can't do there is an error.
    Target(Os),
    /// All of them, as an editor does: what some can't do is a warning.
    EverySystem,
}

/// Each use of a C library name in a branch left out for this target, which is never
/// resolved, so [`infer`] can't see it: against the systems the branch is for. Compiling
/// for one system, that's only names no system has.
pub fn check_left_out(ast: &Ast, checking: Checking) -> Vec<Unavailable> {
    let branches = branches(ast);
    let names = libc_names();
    let mut errors: Vec<Unavailable> = Vec::new();
    for (id, expr) in ast.exprs.iter() {
        let path = match expr {
            Expr::Var(path) | Expr::Call { callee: path, .. } => path,
            _ => continue,
        };
        let Some(name) = libc_name(path) else {
            continue;
        };
        let span = ast.exprs.span(id);
        if is_libc_source(&span.source) {
            continue;
        }
        let around: Vec<&Branch> = (branches.iter())
            .filter(|b| contains(&b.within, span))
            .collect();
        let compiled_for = (around.iter()).fold(Systems::OSES, |on, b| on.and(b.systems));
        let left_out = around.iter().any(|b| b.left_out);
        let on = names.get(name).copied().unwrap_or(Systems::NONE);
        let missing = compiled_for.without(on);
        let wanted = checking == Checking::EverySystem || on.is_empty();
        if !left_out || !wanted || missing.is_empty() || compiled_for.is_empty() {
            continue;
        }
        let name_span = &path.name().span;
        if errors.iter().any(|e| e.span == *name_span) {
            continue;
        }
        errors.push(Unavailable {
            name: name.to_string(),
            span: name_span.clone(),
            missing,
            on,
            in_std: crate::stdlib::contains(FilePath::new(span.source.identifier())),
        });
    }
    errors
}

/// `X` of `c::X` and `som::c::X`.
fn libc_name(path: &Path) -> Option<&str> {
    let names: Vec<&str> = path.segments.iter().map(|s| &*s.name).collect();
    match names[..] {
        ["c", name] | ["som", "c", name] => Some(name),
        _ => None,
    }
}

fn is_libc_source(source: &Source) -> bool {
    let dir = crate::stdlib::root().map(|root| root.join(toolchain::LIBC_BINDINGS_DIR));
    dir.is_some_and(|dir| FilePath::new(source.identifier()).starts_with(dir))
}

/// A branch of an `@if` on the system, among statements or around items, or what comes after
/// one that leaves on some systems.
struct Branch {
    /// From its first statement to its last, or from `{` to `}` around items.
    within: Span,
    /// What it's compiled for.
    systems: Systems,
    /// Not for the target: never resolved.
    left_out: bool,
}

fn branches(ast: &Ast) -> Vec<Branch> {
    let mut out = item_branches(ast);
    out.extend(after_leaving(ast));
    for (id, stmt) in ast.stmts.iter() {
        let Stmt::If {
            condition,
            then,
            otherwise,
        } = stmt
        else {
            continue;
        };
        if !ast.settled.contains(&id) {
            continue;
        }
        let Some(systems) = systems_of(ast, *condition) else {
            continue;
        };
        let taken = ast.decided.get(&id).copied();
        if let Some(within) = covering(ast, then) {
            let left_out = taken == Some(false);
            out.push(Branch {
                within,
                systems,
                left_out,
            });
        }
        if let Some(within) = otherwise.as_deref().and_then(|o| covering(ast, o)) {
            let left_out = taken == Some(true);
            out.push(Branch {
                within,
                systems: systems.not(),
                left_out,
            });
        }
    }
    out
}

/// What comes after each `@if WINDOWS { return }` in its block: for the systems that get there.
fn after_leaving(ast: &Ast) -> Vec<Branch> {
    let mut lists: Vec<(&[Id<Stmt>], Option<Id<Expr>>)> = Vec::new();
    for (_, expr) in ast.exprs.iter() {
        if let Expr::Block { stmts, value } = expr {
            lists.push((stmts, *value));
        }
    }
    for (_, stmt) in ast.stmts.iter() {
        match stmt {
            Stmt::Loop { body } | Stmt::While { body, .. } | Stmt::For { body, .. } => {
                lists.push((body, None))
            }
            Stmt::If {
                then, otherwise, ..
            } => {
                lists.push((then, None));
                lists.extend(otherwise.as_deref().map(|o| (o, None)));
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (stmts, value) in lists {
        for (i, &stmt) in stmts.iter().enumerate() {
            let systems = goes_past(ast, stmt);
            if systems == Systems::ALL {
                continue;
            }
            let rest = covering(ast, &stmts[i + 1..]);
            let value = value.map(|v| ast.exprs.span(v).clone());
            out.extend(rest.into_iter().chain(value).map(|within| Branch {
                within,
                systems,
                left_out: false,
            }));
        }
    }
    out
}

/// The systems on which running `stmt` can go on to what's after it. One that leaves on all of
/// them says nothing about systems: what's after it is unreachable, and still checked for all.
fn goes_past(ast: &Ast, stmt: Id<Stmt>) -> Systems {
    match past(ast, stmt) {
        on if on.is_empty() => Systems::ALL,
        on => on,
    }
}

fn past(ast: &Ast, stmt: Id<Stmt>) -> Systems {
    /// Nothing is settled: an `if` leaves when both of its branches do.
    struct Unsettled<'a>(&'a Ast);
    impl som_ast::Settled for Unsettled<'_> {
        fn settled_if(&self, _: Id<Stmt>) -> Option<bool> {
            None
        }
        fn chosen_match(&self, _: Id<Expr>) -> Option<Id<Expr>> {
            None
        }
        // By its name alone: which function is called isn't known here.
        fn never_returns(&self, expr: Id<Expr>) -> bool {
            matches!(&self.0.exprs[expr], Expr::Call { callee, .. }
                if self.0.funcs.iter().any(|(_, f)| f.never_returns && f.name.name == callee.name().name))
        }
    }
    let all_past =
        |stmts: &[Id<Stmt>]| (stmts.iter()).fold(Systems::ALL, |on, &stmt| on.and(past(ast, stmt)));
    if let Stmt::If {
        then, otherwise, ..
    } = &ast.stmts[stmt]
    {
        let (on_then, on_otherwise) =
            branch_systems(ast, stmt).unwrap_or((Systems::ALL, Systems::ALL));
        let past_then = on_then.and(all_past(then));
        let past_otherwise = on_otherwise.and(all_past(otherwise.as_deref().unwrap_or_default()));
        return past_then.or(past_otherwise);
    }
    let flow = som_ast::Flow {
        ast,
        settled: &Unsettled(ast),
    };
    match flow.stmt_leaves(stmt) {
        true => Systems::NONE,
        false => Systems::ALL,
    }
}

/// The systems each branch of an `@if` on the system or the GPU is compiled for, `None` for
/// any other statement.
fn branch_systems(ast: &Ast, id: Id<Stmt>) -> Option<(Systems, Systems)> {
    let everywhere = Systems::GPU.or(Systems::OSES);
    // `@if GPU_SUPPORTS_RAY_QUERIES`: its own branch is compiled only for the GPU, the other
    // for every system, the GPU too.
    if let Some(&then_rays) = ast.ray_query_ifs.get(&id) {
        return Some(match then_rays {
            true => (Systems::GPU, everywhere),
            false => (everywhere, Systems::GPU),
        });
    }
    // `@if GPU`: both branches are compiled, the first for the GPU and the other not.
    if let Some(&then_gpu) = ast.gpu_ifs.get(&id) {
        return Some(match then_gpu {
            true => (Systems::GPU, Systems::OSES),
            false => (Systems::OSES, Systems::GPU),
        });
    }
    let Stmt::If { condition, .. } = &ast.stmts[id] else {
        return None;
    };
    if !ast.settled.contains(&id) {
        return None;
    }
    let systems = systems_of(ast, *condition)?;
    // On the GPU, the target's branch is taken.
    let taken = ast.decided.get(&id).copied();
    let gpu_if = |taken_here: bool| match taken_here {
        true => Systems::GPU,
        false => Systems::NONE,
    };
    Some((
        systems.and(Systems::OSES).or(gpu_if(taken == Some(true))),
        (systems.not().and(Systems::OSES)).or(gpu_if(taken == Some(false))),
    ))
}

/// The branches around items that were read: the others aren't parsed. A member of an impl
/// block inside an `@if` there is a branch of its own.
fn item_branches(ast: &Ast) -> Vec<Branch> {
    let members = (ast.funcs.iter()).filter_map(|(f, func)| {
        let systems = (func.when.iter())
            .filter_map(|&condition| systems_of(ast, condition))
            .fold(Systems::ALL, Systems::and);
        (systems != Systems::ALL).then(|| Branch {
            within: ast.funcs.span(f).clone(),
            systems,
            left_out: false,
        })
    });
    (ast.item_branches.iter())
        .map(|branch| {
            let systems = (branch.conditions.iter())
                .filter_map(|&(condition, holds)| {
                    let on = systems_of(ast, condition)?;
                    Some(if holds { on } else { on.not() })
                })
                .fold(Systems::ALL, Systems::and);
            Branch {
                within: branch.span.clone(),
                systems,
                left_out: false,
            }
        })
        .chain(members)
        .collect()
}

/// The systems each function inside an `@if` around items is compiled for. A shader is
/// compiled with the target's branch.
fn declared_for(ast: &Ast) -> HashMap<Id<Func>, Systems> {
    let branches = item_branches(ast);
    if branches.is_empty() {
        return HashMap::new();
    }
    (ast.funcs.iter())
        .filter_map(|(f, _)| {
            let span = ast.funcs.span(f);
            let on = (branches.iter())
                .filter(|b| contains(&b.within, span))
                .fold(Systems::ALL, |on, b| on.and(b.systems.or(Systems::GPU)));
            (on != Systems::ALL).then_some((f, on))
        })
        .collect()
}

/// The words in the branches around items that weren't read. A function named there may well
/// be declared for the other systems too.
fn words_unread(ast: &Ast) -> HashSet<&str> {
    (ast.skipped.iter())
        .flat_map(|s| {
            let range = s.span.start_offset..s.span.start_offset + s.span.length;
            s.span.source.content()[range].split(|c: char| !c.is_alphanumeric() && c != '_')
        })
        .collect()
}

/// From the start of the first of `stmts` to the end of the last.
fn covering(ast: &Ast, stmts: &[Id<Stmt>]) -> Option<Span> {
    let first = ast.stmts.span(*stmts.first()?);
    let last = ast.stmts.span(*stmts.last()?);
    let mut span = first.clone();
    span.length = last.start_offset + last.length - first.start_offset;
    span.end = last.end;
    Some(span)
}

fn contains(within: &Span, span: &Span) -> bool {
    within.source.identifier() == span.source.identifier()
        && within.start_offset <= span.start_offset
        && span.start_offset + span.length <= within.start_offset + within.length
}

/// What a function uses that's not on every system: a C library name, or a function of
/// the program's.
#[derive(Debug, Clone)]
enum Need {
    Libc(String),
    /// One of WGSL's, from an `extern "wgsl"` block.
    Gl(String),
    /// One of JavaScript's, from an `extern "….js"` block: the web's alone.
    Js(String),
    Func(Id<Func>),
}

/// A call or name in a function, and the systems the code around it is compiled for.
struct Use {
    site: Span,
    need: Need,
    compiled_for: Systems,
}

/// The systems each function can run on, worked out from what it uses: a function can't run
/// where something it calls, outside an `@if` that leaves that system out, can't, nor where
/// the `@if` it's declared in leaves it out.
pub struct Inferred {
    systems: HashMap<Id<Func>, Systems>,
    /// What each function in an `@if` around items is compiled for.
    declared_for: HashMap<Id<Func>, Systems>,
    uses: HashMap<Id<Func>, Vec<Use>>,
}

impl Inferred {
    fn of(&self, f: Id<Func>) -> Systems {
        self.systems.get(&f).copied().unwrap_or(Systems::ALL)
    }

    fn declared_for(&self, f: Id<Func>) -> Systems {
        self.declared_for.get(&f).copied().unwrap_or(Systems::ALL)
    }

    fn needs(&self, need: &Need) -> Systems {
        match need {
            Need::Libc(name) => libc_names().get(name).copied().unwrap_or(Systems::OSES),
            Need::Gl(_) => Systems::GPU,
            Need::Js(_) => Systems::of(Os::Web),
            Need::Func(f) => self.of(*f),
        }
    }

    /// The first use in `f` that can't run on `system`, one system.
    fn blocker(&self, f: Id<Func>, system: Systems) -> Option<&Use> {
        (self.uses.get(&f)?.iter())
            .find(|u| u.compiled_for.has(system) && !self.needs(&u.need).has(system))
    }
}

pub fn infer(ast: &Ast, names: &Names) -> Inferred {
    let declared_for = declared_for(ast);
    let mut uses = HashMap::new();
    for (f, func) in ast.funcs.iter() {
        let Some(body) = func.body else { continue };
        let mut found = Vec::new();
        Walk {
            ast,
            names,
            found: &mut found,
        }
        .expr(body, declared_for.get(&f).copied().unwrap_or(Systems::ALL));
        if !found.is_empty() {
            uses.insert(f, found);
        }
    }
    let elsewhere = words_unread(ast);
    // A call names the first of its overloads here, whichever it is: another may be for the
    // other systems.
    let overloaded = |f| (names.try_func(f)).is_some_and(|def| names.overloads(def).len() > 1);
    let systems = (declared_for.iter())
        .filter(|&(&f, _)| !elsewhere.contains(&*ast.funcs[f].name.name) && !overloaded(f))
        .map(|(&f, &on)| (f, on))
        .collect();
    let mut inferred = Inferred {
        systems,
        declared_for,
        uses,
    };
    // Each pass can only take systems away, so it settles.
    loop {
        let mut changed = false;
        for (&f, found) in &inferred.uses {
            let lost = (found.iter()).fold(Systems::NONE, |lost, u| {
                lost.or(u.compiled_for.without(inferred.needs(&u.need)))
            });
            let systems = inferred.of(f).without(lost);
            if systems != inferred.of(f) {
                inferred.systems.insert(f, systems);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    inferred
}

/// Collects the uses in a function body, knowing the systems each is compiled for.
struct Walk<'a, 'u> {
    ast: &'a Ast,
    names: &'a Names,
    found: &'u mut Vec<Use>,
}

impl Walk<'_, '_> {
    fn expr(&mut self, id: Id<Expr>, compiled_for: Systems) {
        if let Some(need) = self.need(id) {
            self.found.push(Use {
                site: self.ast.exprs.span(id).clone(),
                need,
                compiled_for,
            });
        }
        match &self.ast.exprs[id] {
            Expr::Block { stmts, value } => {
                let on = self.stmts(stmts, compiled_for);
                if let Some(value) = value {
                    self.expr(*value, on);
                }
            }
            other => other.for_each_child(|child| self.child(child, compiled_for)),
        }
    }

    fn child(&mut self, child: Child, compiled_for: Systems) {
        match child {
            Child::Expr(e) => self.expr(e, compiled_for),
            Child::Stmt(s) => self.stmt(s, compiled_for),
        }
    }

    /// Walks `stmts`, and gives the systems that get past them.
    fn stmts(&mut self, stmts: &[Id<Stmt>], compiled_for: Systems) -> Systems {
        stmts.iter().fold(compiled_for, |on, &stmt| {
            self.stmt(stmt, on);
            on.and(goes_past(self.ast, stmt))
        })
    }

    fn stmt(&mut self, id: Id<Stmt>, compiled_for: Systems) {
        match &self.ast.stmts[id] {
            Stmt::If {
                condition,
                then,
                otherwise,
            } => {
                self.expr(*condition, compiled_for);
                let (on_then, on_otherwise) =
                    branch_systems(self.ast, id).unwrap_or((Systems::ALL, Systems::ALL));
                // A branch left out for this target isn't resolved: `check_left_out` has it.
                let taken = self.ast.decided.get(&id).copied();
                if taken != Some(false) {
                    self.stmts(then, compiled_for.and(on_then));
                }
                if taken != Some(true) {
                    let otherwise = otherwise.as_deref().unwrap_or_default();
                    self.stmts(otherwise, compiled_for.and(on_otherwise));
                }
            }
            Stmt::Loop { body } => {
                self.stmts(body, compiled_for);
            }
            Stmt::While { condition, body } => {
                self.expr(*condition, compiled_for);
                self.stmts(body, compiled_for);
            }
            Stmt::For { iterable, body, .. } => {
                self.expr(*iterable, compiled_for);
                self.stmts(body, compiled_for);
            }
            other => other.for_each_child(|child| self.child(child, compiled_for)),
        }
    }

    /// What expression `id` names that might not be on every system.
    fn need(&self, id: Id<Expr>) -> Option<Need> {
        if !matches!(self.ast.exprs[id], Expr::Var(_) | Expr::Call { .. }) {
            return None;
        }
        let def = self.names.def(self.names.expr(id)?);
        match def.kind {
            _ if is_libc_source(&def.span.source) => Some(Need::Libc(def.name.to_string())),
            DefKind::Func(f) if self.ast.gpu_builtins.contains(&f) => {
                Some(Need::Gl(def.name.to_string()))
            }
            DefKind::Func(f) if self.ast.js_funcs.contains(&f) => {
                Some(Need::Js(def.name.to_string()))
            }
            DefKind::Func(f) => Some(Need::Func(f)),
            _ => None,
        }
    }
}

/// The functions named where a shader is asked for, `gpu::fragment(stripes)`: they run on the
/// GPU. One passed on to be asked for, like `Material::new(vertex, fragment)` does, isn't seen
/// here, as the request is in generic code; the shader compiler says what it can't compile.
fn asked_for_as_shaders(ast: &Ast, names: &Names) -> HashSet<Id<Func>> {
    use som_lang::LangFunc;
    let requests: Vec<_> = [
        LangFunc::Vertex,
        LangFunc::Fragment,
        LangFunc::Compute,
        LangFunc::VertexWithRayQueries,
        LangFunc::FragmentWithRayQueries,
        LangFunc::ComputeWithRayQueries,
    ]
    .into_iter()
    .filter_map(|lang| names.lang_func(lang))
    .collect();
    let mut shaders = HashSet::new();
    for (id, expr) in ast.exprs.iter() {
        let Expr::Call { args, .. } = expr else {
            continue;
        };
        let asks = names.expr(id).is_some_and(|def| requests.contains(&def));
        let Some(&given) = args.first().filter(|_| asks) else {
            continue;
        };
        if let Some(def) = names.expr(given)
            && let DefKind::Func(f) = names.def(def).kind
        {
            shaders.insert(f);
        }
    }
    shaders
}

/// A function everything else is reached from, which has to run on every system: `main`,
/// a `@test`, or what the standard library offers.
fn is_entry(ast: &Ast, names: &Names, f: Id<Func>) -> bool {
    let func = &ast.funcs[f];
    let def = names.def(names.func(f));
    let main = *func.name.name == *som_lang::ENTRY_POINT && def.module == ast.root_module();
    let in_std = crate::stdlib::contains(FilePath::new(def.span.source.identifier()));
    let offered =
        in_std && func.visibility == Visibility::Public && !is_libc_source(&def.span.source);
    main || func.test || offered
}

/// An entry point that, through what it calls, uses what some system doesn't have.
#[derive(Debug)]
pub struct CantRun {
    function: String,
    missing: Systems,
    /// One for each call in the entry point that some system can't run.
    reasons: Vec<Reason>,
    in_std: bool,
}

#[derive(Debug)]
struct Reason {
    /// The call in the entry point.
    site: Span,
    /// What's called, from the entry point down to what a system doesn't have.
    chain: Vec<String>,
    /// The systems the last of them is on.
    on: Systems,
}

impl CantRun {
    pub fn span(&self) -> &Span {
        &self.reasons[0].site
    }

    pub fn to_diagnostic(&self) -> Diagnostic {
        // What each reason comes down to: `c::fork`, `c::setenv`.
        let mut unavailable: Vec<&str> = Vec::new();
        for reason in &self.reasons {
            let last = reason.chain.last().map_or("", String::as_str);
            if !unavailable.contains(&last) {
                unavailable.push(last);
            }
        }
        let verb = if unavailable.len() == 1 {
            " is"
        } else {
            " are"
        };
        let mut d = Diagnostic::error(msg![
            Message::list(unavailable.iter().map(m::func), " and "),
            verb,
            " not available on ",
            self.missing.names()
        ]);
        for (i, reason) in self.reasons.iter().enumerate() {
            let label = msg!["only on ", reason.on.names()];
            d = d.with_label(match i {
                0 => Label::primary(reason.site.clone(), label),
                _ => Label::secondary(reason.site.clone(), label),
            });
        }
        for reason in &self.reasons {
            let first = reason.chain.first().cloned().unwrap_or_default();
            if reason.chain.len() > 1 {
                let mut chain = vec![self.function.clone()];
                chain.extend(reason.chain.iter().cloned());
                d = d.with_hint(msg![m::code(chain.join(" → "))]);
            }
            d = d.with_hint(msg![
                "call ",
                m::func(&first),
                " inside ",
                m::code(format!("@if {} {{ … }}", reason.on.condition(self.in_std))),
            ]);
        }
        d.with_hint("with something else for the other systems")
    }
}

/// The entry points that can't run on the systems `checking` is for, each with why.
pub fn check_entries(
    ast: &Ast,
    names: &Names,
    inferred: &Inferred,
    checking: Checking,
) -> Vec<CantRun> {
    let systems = match checking {
        Checking::Target(os) => Systems::of(os),
        Checking::EverySystem => Systems::OSES,
    };
    let mut errors = Vec::new();
    let shaders = asked_for_as_shaders(ast, names);
    for &f in inferred.systems.keys() {
        // A shader runs on the GPU; an entry point on the systems it's compiled for.
        let checked = match (shaders.contains(&f), is_entry(ast, names, f)) {
            (true, false) => Systems::GPU,
            (true, true) => systems.or(Systems::GPU),
            (false, true) => systems,
            (false, false) => continue,
        };
        let missing = (checked.and(inferred.declared_for(f))).without(inferred.of(f));
        if missing.is_empty() {
            continue;
        }
        let mut reasons: Vec<Reason> = Vec::new();
        for system in missing.each() {
            let Some(first) = inferred.blocker(f, system) else {
                continue;
            };
            if reasons.iter().any(|r| r.site == first.site) {
                continue;
            }
            let (chain, on) = chain(ast, inferred, &first.need, system);
            reasons.push(Reason {
                site: first.site.clone(),
                chain,
                on,
            });
        }
        if reasons.is_empty() {
            continue;
        }
        reasons.sort_by_key(|r| r.site.start_offset);
        let site = &ast.funcs[f].name.span;
        errors.push(CantRun {
            function: ast.funcs[f].name.name.to_string(),
            missing,
            reasons,
            in_std: crate::stdlib::contains(FilePath::new(site.source.identifier())),
        });
    }
    errors.sort_by_key(|e| {
        (
            e.span().source.identifier().to_string(),
            e.span().start_offset,
        )
    });
    errors
}

/// What `need` calls, down to what `os` doesn't have, and the systems that has.
fn chain(ast: &Ast, inferred: &Inferred, need: &Need, system: Systems) -> (Vec<String>, Systems) {
    let mut chain = Vec::new();
    let mut need = need.clone();
    let mut seen = HashSet::new();
    loop {
        match need {
            Need::Libc(name) => {
                chain.push(format!("c::{name}"));
                let on = libc_names().get(&name).copied().unwrap_or(Systems::NONE);
                return (chain, on);
            }
            Need::Gl(name) => {
                chain.push(format!("gl::{name}"));
                return (chain, Systems::GPU);
            }
            Need::Js(name) => {
                chain.push(name);
                return (chain, Systems::of(Os::Web));
            }
            Need::Func(g) => {
                chain.push(ast.funcs[g].name.name.to_string());
                match inferred.blocker(g, system) {
                    Some(next) if seen.insert(g) => need = next.need.clone(),
                    _ => return (chain, inferred.of(g)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A repeated declaration goes with what's said above it, an attribute laid out over
    /// lines too (as `som format` lays out a long one), and only that.
    #[test]
    fn blank_takes_an_attribute_laid_out_over_lines() {
        let text = "extern \"c\" {\n    \
            pub fn kept(\n        a: i32,\n    ) -> i32\n    \
            /// Its docs.\n    \
            @c_type(\n        \"int (int)\"\n    )\n    \
            pub fn repeated(a: i32) -> i32\n}\n";
        let source = Source::from_raw_at(text, "c.som");
        let mut ast = Ast::default();
        let module = ast.add_module(som_lang::LIBC_MODULE, "c.som".into());
        let _ = som_parser::parse_file(Arc::new(source), &mut ast, module);
        let spans: Vec<Span> = (declared(&ast, module).into_iter())
            .filter(|(name, _)| *name == "repeated")
            .map(|(_, span)| span)
            .collect();
        let blanked = blank(text, &spans);
        assert_eq!(blanked.len(), text.len());
        let lines: Vec<&str> = blanked.lines().map(str::trim).collect();
        assert_eq!(
            lines,
            [
                "extern \"c\" {",
                "pub fn kept(",
                "a: i32,",
                ") -> i32",
                "",
                "",
                "",
                "",
                "",
                "}"
            ]
        );
    }
}
