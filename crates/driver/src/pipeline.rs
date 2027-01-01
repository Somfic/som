//! The passes after loading, in order, shared by building (which stops at the first pass
//! with errors) and editor tooling (which carries on as far as it can).

use som_ast::Ast;
use som_borrowcheck::BorrowError;
use som_base::parallel::{beside, joined};
use som_mir::Mir;
use som_resolve::{Names, Scopes};
use som_typeck::{TypeCall, TypeError, Typed, Value};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use crate::imports::suggest_imports;
use crate::timings::time;
use crate::{Error, Options, Warning, headers, libraries, targets};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum OnError {
    Stop,
    Continue,
}

/// Why something can't be worked out while compiling.
pub(crate) enum Stuck {
    /// It runs a function with an error in it, one already found: which of those.
    Broken(#[allow(dead_code)] Vec<usize>),
    Wrong(Vec<Error>),
}

impl Stuck {
    /// In a program without errors so far.
    fn wrong(self) -> Vec<Error> {
        match self {
            Stuck::Broken(_) => Vec::new(),
            Stuck::Wrong(errors) => errors,
        }
    }
}

/// The pipeline stopped at errors, under [`OnError::Stop`].
pub(crate) struct Stopped;

pub(crate) struct Passes<'a> {
    options: &'a Options,
    /// The standard library, checked once, which the program was loaded after.
    pub library: Option<&'a crate::Session>,
    on_error: OnError,
    pub errors: Vec<Error>,
    pub warnings: Vec<Warning>,
    pub known: std::collections::HashMap<som_ast::Id<som_ast::Expr>, som_prove::knowledge::Knowledge>,
    /// What the program's `@draft`s leave to be checked as it runs.
    pub unproven: crate::LeftUnproven,
    /// Which part of the program is lowered, if it's lowered in two (see `incremental`), and what came
    /// of it besides the MIR.
    pub part: Option<som_lower::Part<'a>>,
    pub apart: Option<Apart>,
    /// The base's shaders, for a program after one.
    pub shaded: &'a [(som_mir::FuncId, crate::Shader)],
    /// What the base has the compiler say.
    pub said: &'a [som_comptime::Said],
    /// The function each shader made was made of, in their order.
    pub entries: Vec<som_mir::FuncId>,
}

/// What lowering a part of a program gives besides its MIR.
pub(crate) struct Apart {
    pub roots: som_lower::Roots,
    pub run: Vec<som_mir::FuncId>,
    pub kept: som_lower::Kept,
    pub stale: bool,
}

/// How a program is lowered, besides whole.
#[derive(Clone, Copy)]
pub(crate) enum How<'a> {
    Whole,
    /// Giving what it lowered, to be saved.
    Save,
    Part(som_lower::Part<'a>),
}

/// A program lowered, and what [`How`] asked for besides.
pub(crate) struct Lowered {
    pub mir: Mir,
    pub own: Option<som_lower::Saved>,
    pub apart: Option<Apart>,
}

/// A program with its names resolved and its types checked.
pub(crate) struct Front {
    pub ast: Ast,
    pub names: Names,
    /// What each module sees by name, for the editor.
    pub scopes: Scopes,
    pub typed: Typed,
    /// The library files its `extern "…"` blocks link.
    pub libraries: Vec<PathBuf>,
}

impl<'a> Passes<'a> {
    pub fn new(options: &'a Options, on_error: OnError) -> Self {
        Passes {
            options,
            library: None,
            on_error,
            errors: Vec::new(),
            warnings: Vec::new(),
            known: Default::default(),
            unproven: Default::default(),
            part: None,
            apart: None,
            shaded: &[],
            said: &[],
            entries: Vec::new(),
        }
    }

    pub fn report(&mut self, errors: impl IntoIterator<Item = Error>) -> Result<(), Stopped> {
        // Once each: what a function that `yields` is written with is in several of what it's written out as.
        let mut said: HashSet<String> = self.errors.iter().map(|e| format!("{e:?}")).collect();
        self.errors.extend(errors.into_iter().filter(|e| said.insert(format!("{e:?}"))));
        match self.on_error {
            OnError::Stop if !self.errors.is_empty() => Err(Stopped),
            _ => Ok(()),
        }
    }

    /// Checks libraries, resolves names and checks types.
    pub fn front(&mut self, mut ast: Ast) -> Result<Front, Stopped> {
        let toolchain = &self.options.toolchain;
        // Missing functions and mismatched ones are reported together.
        let (libraries, library_errors) =
            time("c libraries", || libraries::check(&mut ast, toolchain));
        let (header_errors, header_warnings) =
            time("c headers", || headers::check_declarations(&ast, toolchain));
        self.warnings
            .extend(header_warnings.into_iter().map(Warning::Library));
        self.report(
            (library_errors.into_iter())
                .chain(header_errors)
                .map(Error::Library),
        )?;

        let checking = match self.options.every_system {
            true => targets::Checking::EverySystem,
            false => targets::Checking::Target(toolchain.target.os()),
        };
        let left_out_at = self.warnings.len();
        let parens = som_parser::needless_parens(&ast);
        self.warnings
            .extend(parens.into_iter().map(Warning::NeedlessParens));
        let semicolons = som_parser::needless_semicolons(&ast);
        self.warnings
            .extend(semicolons.into_iter().map(Warning::NeedlessSemicolon));
        let commas = som_parser::needless_commas(&ast);
        self.warnings
            .extend(commas.into_iter().map(Warning::NeedlessComma));
        let (resolved, mut resolve_errors) = time("resolve", || match self.library {
            Some(library) => som_resolve::resolve_unit_after(&ast, &library.resolved),
            None => som_resolve::resolve_unit(&ast),
        });
        let (names, scopes) = resolved.into_parts();
        let qualifiers = names.needless_qualifiers();
        let modules = names.needless_modules();
        // `Shape::` of `Shape::Empty` in `impl Shape`, where `Empty` alone would do: only that's said.
        let left_out: std::collections::HashSet<(&str, usize)> =
            (qualifiers.iter().chain(&modules)).map(|q| (q.source.identifier(), q.start_offset)).collect();
        let could_be_self = (som_parser::could_be_self(&ast).into_iter())
            .filter(|s| !left_out.contains(&(s.source.identifier(), s.start_offset)));
        self.warnings.extend(could_be_self.map(Warning::CouldBeSelf));
        let params = som_parser::needless_impl_params(&ast);
        self.warnings.extend(params.into_iter().map(Warning::NeedlessImplParams));
        self.warnings.extend(qualifiers.into_iter().map(Warning::NeedlessQualifier));
        self.warnings.extend(modules.into_iter().map(Warning::NeedlessModule));
        suggest_imports(&ast, &mut resolve_errors, self.options);
        let pointer_bytes = toolchain.target.pointer_bytes();
        let rounds = match self.library {
            Some(library) => Rounds::After(&library.typeck),
            None => Rounds::Whole,
        };
        let (left_out, cant_run, (typed, type_errors, _)) = std::thread::scope(|scope| {
            // Whatever's found is about another system, but for a name no system has.
            let left_out = beside(scope, || targets::check_left_out(&ast, checking));
            let cant_run = beside(scope, || {
                targets::check_entries(&ast, &names, &targets::infer(&ast, &names), checking)
            });
            let typed = time("typecheck", || {
                typecheck_unit_rounds(&ast, &names, pointer_bytes, rounds)
            });
            time("systems", || (joined(left_out), joined(cant_run), typed))
        });
        let left_out = left_out.into_iter().map(Warning::Unavailable);
        self.warnings.splice(left_out_at..left_out_at, left_out);
        if self.options.every_system {
            self.warnings
                .extend(cant_run.into_iter().map(Warning::CantRun));
            self.report(resolve_errors.into_iter().map(Error::Resolve))?;
        } else {
            self.report(
                (resolve_errors.into_iter().map(Error::Resolve))
                    .chain(cant_run.into_iter().map(Error::CantRun)),
            )?;
        }

        self.report(type_errors)?;
        Ok(Front {
            ast,
            names,
            scopes,
            typed,
            libraries,
        })
    }

    /// Proves, lowers, borrow-checks and works out what's run while compiling. Only a
    /// program with no errors so far is lowered: `None` for one with them. Calls in types
    /// only an instance of a generic function has are worked out into `front.typed`.
    pub fn back(&mut self, front: &mut Front) -> Result<Option<Mir>, Stopped> {
        if !self.errors.is_empty() {
            return Ok(None);
        }
        let Front {
            ast,
            names,
            typed,
            scopes,
            ..
        } = front;
        ast.strict = self.options.strict;
        // Without the standard library precompiled, which of its `+`s fit is found now too.
        let precompiled_too = self.library.is_none();
        let (ast, scopes) = (&*ast, &*scopes);
        let (proven, lints) = std::thread::scope(|scope| {
            let lints = beside(scope, || lints(ast, names, typed));
            let proven = time("prove", || {
                som_prove::prove_all_knowing(
                    ast,
                    names,
                    typed,
                    precompiled_too,
                    self.options.knowledge,
                )
            });
            (proven, time("lints", || joined(lints)))
        });
        self.warnings.extend(lints);
        self.known = proven.known;
        // What's known in a function with a branch for another system, or another constant,
        // is only what's known here: `n` set only in `@if WINDOWS { n = 5 }` is always `0`.
        let unseen = time("unseen", || crate::unseen::Unseen::new(ast, typed));
        let elsewhere = |span: &som_base::Span| {
            crate::unseen::function_around(ast, span).is_some_and(|f| unseen.any_in(&f))
        };
        self.warnings.extend(
            (proven.needless_casts.into_iter())
                .filter(|span| !elsewhere(span))
                .map(Warning::NeedlessCast),
        );
        // `f() else 0` of an `f` that fails only in `@if WINDOWS { fail … }`.
        let fails_elsewhere = |found: &som_prove::findings::Found| match found {
            som_prove::findings::Found::NeedlessElse {
                never_fails: Some(name),
                ..
            }
            | som_prove::findings::Found::NeedlessTry { func: name, .. } => (ast.funcs.iter()).any(|(f, func)| {
                f.unit() == ast.unit
                    && *func.name.name == **name
                    && unseen.any_in(ast.funcs.span(f))
            }),
            _ => false,
        };
        let own = own_files(ast);
        let settled: Vec<_> = (proven.settled.into_iter())
            .filter(|s| own.contains(s.span.source.identifier()) && !elsewhere(&s.span))
            .collect();
        // What's said of a condition already isn't said again.
        let said = |span: &som_base::Span| {
            settled.iter().any(|s| {
                s.span.source.identifier() == span.source.identifier()
                    && s.span.start_offset == span.start_offset
            })
        };
        self.warnings.extend(
            (proven.found.into_iter())
                .filter(|f| {
                    own.contains(f.span().source.identifier())
                        && !said(f.span())
                        && !elsewhere(f.span())
                        && !fails_elsewhere(f)
                })
                .map(Warning::Proven),
        );
        self.warnings
            .extend(settled.into_iter().map(Warning::SettledCondition));
        typed.mark_fits(proven.fits);
        self.unproven = crate::LeftUnproven {
            checks: proven.unproven.count(),
            functions: proven.drafts,
        };
        let drafted = time("drafted", || crate::drafted::find(ast, names, typed, &proven.unproven));
        self.warnings.extend(drafted.into_iter().map(Warning::Drafted));
        typed.mark_unproven(proven.unproven);
        self.report(proven.errors.into_iter().map(Error::Prove))?;
        if !self.errors.is_empty() {
            return Ok(None);
        }

        let pointer_bytes = self.options.toolchain.target.pointer_bytes();
        // What the libraries' checks lowered, taken as it is.
        let saved = self.library.map_or(&[][..], |l| &l.lowered[..]);
        let base = match self.part {
            Some(som_lower::Part::After(base)) => Some(base.mir),
            _ => None,
        };
        let how = self.part.map_or(How::Whole, How::Part);
        let of_generics = |typed: &Typed| generic_borrow_errors(ast, names, typed, base);
        let named_in = |typed: &Typed| crate::signatures::named_constants(ast, names, typed, scopes, &unseen, base);
        // What else is found from the types alone, beside it.
        let (lowered, generics, named) = std::thread::scope(|scope| {
            let types = &*typed;
            let generics = beside(scope, move || of_generics(types));
            let named = beside(scope, move || named_in(types));
            let lowered = time("lower", || lower_instances(ast, names, types, saved, how));
            time("beside", || (lowered, joined(generics), joined(named)))
        });
        let (lowered, generics, named) = match lowered {
            // Calls in types were left to work out: with them, all again.
            Ok(lowered) if !lowered.mir.types.unknown_calls().is_empty() => {
                let lowered = time("lower", || lower_rounds(ast, names, typed, pointer_bytes, saved, how));
                (lowered, of_generics(typed), named_in(typed))
            }
            lowered => (lowered, generics, named),
        };
        let mut mir = match lowered {
            Ok(lowered) => {
                self.apart = lowered.apart;
                lowered.mir
            }
            Err(instance_errors) => {
                self.report(instance_errors)?;
                som_lower::lower(ast, names, typed)
            }
        };
        mir.pointer_bytes = pointer_bytes;
        self.report(unchecked_on_gpu(&mir))?;
        let borrows = time("borrowcheck", || borrow_errors(ast, &mir, generics));
        self.report(borrows.into_iter().map(Error::Borrow))?;
        if self.errors.is_empty() {
            let endless = som_borrowcheck::split_coroutines(&mut mir);
            self.report(endless.into_iter().map(Error::Borrow))?;
            // The base has a coroutine whose body it doesn't, so what that holds wasn't known: its code is
            // for a smaller one.
            let grown = |base: &Mir| base.structs.iter().zip(&mir.structs).any(|(a, b)| a.fields.len() != b.fields.len());
            if let (Some(base), Some(apart)) = (base, &mut self.apart) {
                apart.stale |= grown(base);
            }
        }
        // What's worked out while compiling, `@assert(…)` among it: its errors are the
        // program's too.
        if self.errors.is_empty() {
            // Said of the program, where it says it or uses what does: a package's of itself is its
            // author's to see.
            let programs = program_files(ast);
            let own = |span: &som_base::Span| programs.contains(span.source.identifier());
            let ran = time("comptime", || som_comptime::run(&mut mir, &own));
            let said = som_comptime::of_program(&mir, self.said.iter().cloned().chain(ran.said), &own);
            self.warnings.extend(said.into_iter().map(Warning::Reported));
            self.report(ran.errors.into_iter().map(|mut e| {
                e.point_into(own);
                Error::Comptime(e)
            }))?;
        }
        if self.errors.is_empty() {
            self.warnings.extend(
                (time("could be const", || som_comptime::could_be_const(&mir)).into_iter())
                    .filter(|w| own.contains(w.span.source.identifier()) && !elsewhere(&w.span))
                    .map(Warning::CouldBeConst),
            );
            self.warnings
                .extend(named.into_iter().map(Warning::Signature));
        }
        Ok(Some(mir))
    }
}

impl Passes<'_> {
    /// Each shader asked for (`shader::vertex`, `shader::fragment`, `shader::compute`), compiled for
    /// the GPU: what `--emit wgsl` writes. One that can't be is an error.
    ///
    /// Each request then gives its shader's source when it runs too, so code generic over a
    /// shader, like `Shader::fragment`, can call it.
    pub fn shaders(&mut self, mir: &mut Mir) -> Result<Vec<crate::Shader>, Stopped> {
        let made = ShadersMade::of(mir);
        self.shaders_made(mir, made)
    }

    /// [`Passes::shaders`], of those `made` of `mir`.
    pub fn shaders_made(&mut self, mir: &mut Mir, made: ShadersMade) -> Result<Vec<crate::Shader>, Stopped> {
        let ShadersMade { entries, made } = made;
        let mut shaders = Vec::new();
        let mut sources = std::collections::HashMap::new();
        let mut named = std::collections::HashMap::new();
        for (entry, shader) in self.shaded {
            sources.insert(*entry, shader.wgsl.clone());
            named.insert(shader.name.clone(), 1usize);
        }
        let mut errors = Vec::new();
        let taken = self.shaded.iter().map(|(_, shader)| shader.hot.clone()).collect();
        let hot = hot_names(mir, entries.iter().map(|&(entry, _)| entry), taken);
        for ((entry, stage), made) in entries.into_iter().zip(made) {
            match made {
                Ok(wgsl) => {
                    sources.insert(entry, wgsl.clone());
                    // A copy for a GPU with ray queries, beside the other.
                    let mut name = som_shader::short_fn(&mir.funcs[entry].name);
                    if mir.ray_queries.contains(&entry) {
                        name.push_str("_ray_queries");
                    }
                    // Names repeat (a closure in each file is `closure_52`, say): each after the first gets a number,
                    // so that each shader has a file of its own.
                    let seen = named.entry(name.clone()).or_insert(0usize);
                    *seen += 1;
                    if *seen > 1 {
                        name = format!("{name}_{seen}");
                    }
                    self.entries.push(entry);
                    shaders.push(crate::Shader { name, stage, wgsl, hot: hot[&entry].clone() });
                }
                Err(found) => errors.extend(found.into_iter().map(Error::Shader)),
            }
        }
        self.report(errors)?;
        let instances: Vec<_> = (mir.wgsl.iter())
            .filter_map(|(&f, &entry)| entry.map(|e| (f, e)))
            .collect();
        for (instance, entry) in instances {
            if let Some(source) = sources.get(&entry) {
                mir.funcs[instance].body = Some(gives_text(mir, instance, source));
                if self.options.hot {
                    mir.hot.insert(instance, hot[&entry].clone());
                }
            }
        }
        Ok(shaders)
    }
}

/// Each shader a program asks for, made: from the program alone, so they're made at once.
pub(crate) struct ShadersMade {
    entries: Vec<(som_mir::FuncId, som_lang::Stage)>,
    made: Vec<Result<String, Vec<som_shader::ShaderError>>>,
}

impl ShadersMade {
    pub(crate) fn of(mir: &Mir) -> ShadersMade {
        let mut entries: Vec<_> = (mir.stages.iter())
            .filter(|(f, _)| mir.gpu.contains(f))
            .map(|(&f, &stage)| (f, stage))
            .collect();
        // As they're written; the copies of one, written in the same place, as they were made.
        entries.sort_by_key(|&(f, _)| (mir.funcs[f].span.start_offset, f));
        let made = som_base::parallel::map(&entries, |&(entry, _)| som_shader::wgsl(mir, entry));
        ShadersMade { entries, made }
    }
}

/// The name each of `entries` is swapped by while the program runs: `main.stripes`, its file's
/// and its function's, or `main.closure` for a closure, whose own name is its line. After the
/// first of a file's with the same, each gets a number, in the order they're written, so an edit
/// that adds lines keeps every name. A function's instances are told apart by their types.
/// None is one of `taken`, those of the base the program is after.
fn hot_names(
    mir: &Mir,
    entries: impl Iterator<Item = som_mir::FuncId>,
    mut taken: HashSet<String>,
) -> std::collections::HashMap<som_mir::FuncId, String> {
    let mut named: Vec<_> = entries
        .map(|entry| {
            let func = &mir.funcs[entry];
            let file = (func.span.source.path())
                .and_then(|p| p.file_stem())
                .map_or("program".into(), |s| s.to_string_lossy().into_owned());
            let mut name = match func.name.starts_with("closure_") {
                true => "closure".to_string(),
                false => func.name.clone(),
            };
            if mir.ray_queries.contains(&entry) {
                name.push_str("_ray_queries");
            }
            let path = func.span.source.path().map(|p| p.to_path_buf());
            // A generic closure's instances share a place and a name: what they take tells them apart,
            // and then the order they were lowered in.
            let takes: Vec<String> = func.params.iter().map(|&p| mir.display_ty(p)).collect();
            let key = (path, func.span.start_offset, func.name.clone(), takes, entry.index());
            (key, entry, format!("{file}.{name}"))
        })
        .collect();
    named.sort_by(|a, b| a.0.cmp(&b.0));
    let mut seen = std::collections::HashMap::new();
    let mut names = std::collections::HashMap::new();
    for (_, entry, name) in named {
        let n = seen.entry(name.clone()).or_insert(0usize);
        let free = loop {
            *n += 1;
            let named = file_name(&match *n {
                1 => name.clone(),
                n => format!("{name}_{n}"),
            });
            if taken.insert(named.clone()) {
                break named;
            }
        };
        names.insert(entry, free);
    }
    names
}

/// `name` as a file's name on any system: what isn't a letter, digit, `.` or `_` is `_`, and
/// one too long for a file is cut, with its hash after it, so two that start the same differ.
fn file_name(name: &str) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let safe: String = (name.chars())
        .map(|c| match c.is_ascii_alphanumeric() || c == '.' || c == '_' {
            true => c,
            false => '_',
        })
        .collect();
    if safe.len() <= 120 {
        return safe;
    }
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    format!("{}_{:016x}", &safe[..100], hasher.finish())
}

/// A body for function `func` that gives `text`, whatever it's given.
fn gives_text(mir: &Mir, func: som_mir::FuncId, text: &str) -> som_mir::Body {
    use som_mir::*;
    let function = &mir.funcs[func];
    let span = function.span.clone();
    let mut locals = Arena::new();
    let local = |ty, name: Option<&str>| LocalDecl {
        ty,
        name: name.map(str::to_string),
        mutable: false,
        span: span.clone(),
        fixed: false,
    };
    locals.alloc(local(function.ret, None));
    for &param in &function.params {
        locals.alloc(local(param, Some("shader")));
    }
    let value = Const {
        kind: ConstKind::Str(text.to_string()),
        ty: function.ret,
    };
    let mut blocks = Arena::new();
    blocks.alloc(Block {
        stmts: vec![Statement {
            kind: StatementKind::Assign(Place::local(RETURN), Rvalue::Use(Operand::Const(value))),
            span: span.clone(),
            reads: Vec::new(),
        }],
        terminator: Terminator {
            kind: TerminatorKind::Return,
            span,
        },
    });
    Body {
        locals,
        arg_count: function.params.len(),
        outs: Vec::new(),
        two_phase: Vec::new(),
        moved_into: Vec::new(),
        blocks,
    }
}

/// Checks types, working out first the constants needed to: `[i32; SIZE]` of
/// `@const SIZE = next_power_of_two(100);` needs `SIZE` run before the type is known, and
/// `[f32; @channels(A)]` with `A` known needs `channels` run. Each round checks the program
/// with what's worked out so far; the constants and calls it needed are then lowered (only
/// what they run), borrow-checked and run, and it's checked again. A round that works
/// nothing new out is one needed to work itself out.
/// What a unit's type checking starts from, or keeps.
#[derive(Clone, Copy)]
pub(crate) enum Rounds<'a> {
    /// The whole program.
    Whole,
    /// The standard library, keeping what's checked for programs after it.
    Keep,
    /// A program after the units checked before it.
    After(&'a som_typeck::Base),
    /// A library after the units checked before it, keeping what's checked as [`Rounds::Keep`]
    /// does.
    KeepAfter(&'a som_typeck::Base),
}

/// Type checks in rounds, working out the constants and calls in types that need code run
/// between them. With [`Rounds::Keep`] or [`Rounds::KeepAfter`], also gives the last round's
/// checker, for later units.
pub(crate) fn typecheck_unit_rounds(
    ast: &Ast,
    names: &Names,
    pointer_bytes: usize,
    rounds: Rounds,
) -> (Typed, Vec<Error>, Option<som_typeck::Base>) {
    let mut known = som_typeck::ConstValues::default();
    // Calls found needed by what's lowered to run another: typeck doesn't see them.
    let mut waiting: Vec<TypeCall> = Vec::new();
    loop {
        let (checked, base) = match rounds {
            Rounds::Whole => (som_typeck::check_with(ast, names, &known), None),
            Rounds::Keep => {
                let (checked, base) = som_typeck::check_unit(ast, names, &known);
                (checked, Some(base))
            }
            Rounds::After(base) => (som_typeck::check_after(ast, names, &known, base), None),
            Rounds::KeepAfter(base) => {
                let (checked, kept) = som_typeck::check_unit_after(ast, names, &known, base);
                (checked, Some(kept))
            }
        };
        waiting.retain(|call| !known.calls.contains_key(call));
        let mut calls = checked.needed_calls.clone();
        calls.extend(
            waiting
                .iter()
                .filter(|&w| !calls.contains(w))
                .cloned()
                .collect::<Vec<_>>(),
        );
        if (checked.needed.is_empty() && calls.is_empty()) || !checked.errors.is_empty() {
            let errors = checked.errors.into_iter().map(Error::Type).collect();
            return (checked.typed, errors, base);
        }
        let mut progress = false;
        let mut found = Vec::new();
        for &c in &checked.needed {
            match work_out(ast, names, &checked.typed, c, pointer_bytes, &mut found, &[]) {
                Ok(Some(value)) => {
                    known.consts.insert(c, value);
                    progress = true;
                }
                // It needs another constant that isn't worked out yet.
                Ok(None) => {}
                Err(stuck) => return (checked.typed, stuck.wrong(), base),
            }
        }
        match work_out_calls(ast, names, &checked.typed, &calls, pointer_bytes, &[]) {
            Ok((worked, needed)) => {
                progress |= !worked.is_empty();
                known.calls.extend(worked);
                found.extend(needed);
            }
            Err(stuck) => return (checked.typed, stuck.wrong(), base),
        }
        for call in found {
            if !known.calls.contains_key(&call)
                && !calls.contains(&call)
                && !waiting.contains(&call)
            {
                waiting.push(call);
                progress = true;
            }
        }
        if !progress {
            let consts = (checked.needed.iter()).map(|&c| {
                let name = &ast.consts[c].name;
                Error::Type(TypeError::ConstCycle {
                    name: name.name.to_string(),
                    span: name.span.clone(),
                })
            });
            let calls = calls
                .iter()
                .map(|call| call_cycle(names, &checked.typed, call));
            let errors = consts.chain(calls).collect();
            return (checked.typed, errors, base);
        }
    }
}

/// Lowers the program, working out first the calls in types only an instance of a generic
/// function has: `[i32; @next_pow2(N)]` in `f<5>`, which typeck checked once, generically.
/// They're added to `typed`, and it's lowered again.
pub(crate) fn lower_rounds(
    ast: &Ast,
    names: &Names,
    typed: &mut Typed,
    pointer_bytes: usize,
    saved: &[Arc<som_lower::Saved>],
    how: How,
) -> Result<Lowered, Vec<Error>> {
    loop {
        let lowered = lower_instances(ast, names, typed, saved, how)?;
        let mut waiting = lowered.mir.types.unknown_calls().to_vec();
        if waiting.is_empty() {
            return Ok(lowered);
        }
        while !waiting.is_empty() {
            let (worked, found) = work_out_calls(ast, names, typed, &waiting, pointer_bytes, &[]).map_err(Stuck::wrong)?;
            let progress = !worked.is_empty();
            for (call, value) in worked {
                Arc::make_mut(&mut typed.table).know_call(call, value);
            }
            let mut still: Vec<TypeCall> = Vec::new();
            for call in waiting.iter().cloned().chain(found) {
                if typed.table.call_known(&call).is_none() && !still.contains(&call) {
                    still.push(call);
                }
            }
            if !progress && still.iter().all(|call| waiting.contains(call)) {
                return Err(still.iter().map(|c| call_cycle(names, typed, c)).collect());
            }
            waiting = still;
        }
    }
}

/// `call` needed to work itself out.
fn call_cycle(names: &Names, typed: &Typed, call: &TypeCall) -> Error {
    Error::Type(TypeError::TypeCallCycle {
        call: call.text(names),
        span: call_span(names, typed, call),
    })
}

/// Where `call` is written; if that's not known, as for one only an instance has, its
/// function.
fn call_span(names: &Names, typed: &Typed, call: &TypeCall) -> som_base::Span {
    (typed.table.call_span(call).cloned()).unwrap_or_else(|| names.def(call.func).span.clone())
}

/// One pass over `calls`, each worked out by running it, with the program checked so far:
/// what each gives, and the calls found needed on the way, by what one runs. One whose code
/// has a type that isn't known yet waits.
pub(crate) fn work_out_calls(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    calls: &[TypeCall],
    pointer_bytes: usize,
    broken: &[som_base::Span],
) -> Result<(Vec<(TypeCall, Value)>, Vec<TypeCall>), Stuck> {
    let mut worked = Vec::new();
    let mut found = Vec::new();
    for call in calls {
        let som_resolve::DefKind::Func(func) = names.def(call.func).kind else {
            continue;
        };
        let (mut mir, id) = som_lower::lower_call_around(ast, names, typed, func, broken).map_err(Stuck::Broken)?;
        mir.pointer_bytes = pointer_bytes;
        if mentions_unknown(&mir) {
            found.extend(mir.types.unknown_calls().iter().cloned());
            continue;
        }
        let mut errors = som_borrowcheck::check(&mir);
        if errors.is_empty() {
            errors = som_borrowcheck::split_coroutines(&mut mir);
        }
        if !errors.is_empty() {
            return Err(Stuck::Wrong(errors.into_iter().map(Error::Borrow).collect()));
        }
        let span = call_span(names, typed, call);
        let text = call.text(names);
        let function = &mir.funcs[id];
        let args: Vec<som_mir::Const> = (call.args.iter().zip(&function.params))
            .map(|(value, &ty)| arg_const(&mir, names, value.clone(), ty))
            .collect();
        let (value, errors) = som_comptime::call(&mir, id, &args, &format!("@{text}"), &span);
        if !errors.is_empty() {
            return Err(Stuck::Wrong(errors.into_iter().map(Error::Comptime).collect()));
        }
        let Some(value) = value else {
            continue;
        };
        match type_value(ast, names, &mir, value, function.ret) {
            Ok(value) => worked.push((call.clone(), value)),
            Err(gives) => {
                return Err(Stuck::Wrong(vec![Error::Type(TypeError::TypeCallNotValue {
                    call: text,
                    gives,
                    span,
                })]));
            }
        }
    }
    Ok((worked, found))
}

/// `value`, a type argument, as an argument of type `ty` to a function run while compiling.
fn arg_const(mir: &Mir, names: &Names, value: Value, ty: som_mir::TypeId) -> som_mir::Const {
    use som_mir::{Const, ConstKind};
    let kind = match value {
        Value::Int(n) => ConstKind::Int(n as i128),
        Value::Bool(b) => ConstKind::Bool(b),
        Value::Text(text) => ConstKind::Str(text.into()),
        // An enum's tag, first, says which variant it is: its place among them.
        Value::Variant(variant) => {
            let som_resolve::DefKind::Variant { index, .. } = names.def(variant).kind else {
                unreachable!("a variant type argument is a variant")
            };
            let parts = match mir.types.get(ty) {
                som_mir::Ty::Struct(def, args) => mir.struct_def(*def, args).fields.clone(),
                _ => Vec::new(),
            };
            let parts = (parts.into_iter().enumerate())
                .map(|(i, (_, ty))| Const {
                    kind: match i {
                        0 => ConstKind::Int(index as i128),
                        _ => ConstKind::Zeroed,
                    },
                    ty,
                })
                .collect();
            ConstKind::Aggregate(parts)
        }
    };
    Const { kind, ty }
}

/// What a call gave, `kind`, of type `ty`, as a type argument; if it can't be one, what it
/// gave, to say so.
fn type_value(
    ast: &Ast,
    names: &Names,
    mir: &Mir,
    kind: som_mir::ConstKind,
    ty: som_mir::TypeId,
) -> Result<Value, som_base::Message> {
    use som_base::message::code;
    use som_mir::ConstKind;
    match (kind, mir.types.get(ty)) {
        (ConstKind::Int(n), _) if n >= 0 => Ok(Value::Int(n as u128)),
        (ConstKind::Int(n), _) => Err(som_base::msg![code(n)]),
        (ConstKind::Bool(b), _) => Ok(Value::Bool(b)),
        (ConstKind::Zeroed, som_mir::Ty::Bool) => Ok(Value::Bool(false)),
        (ConstKind::Zeroed, som_mir::Ty::Int(_)) => Ok(Value::Int(0)),
        (ConstKind::Aggregate(parts), &som_mir::Ty::Struct(def, _)) => {
            let tag = match parts.first().map(|p| &p.kind) {
                Some(ConstKind::Int(tag)) => *tag,
                _ => 0,
            };
            let som_resolve::DefKind::Struct(s) = names.def(def).kind else {
                return Err(som_base::msg!["a value of type ", code(mir.display_ty(ty))]);
            };
            (ast.structs[s].variants().get(tag as usize))
                .and_then(|v| names.variant(def, &v.name.name))
                .map(Value::Variant)
                .ok_or_else(|| som_base::msg!["a value of type ", code(mir.display_ty(ty))])
        }
        _ => Err(som_base::msg!["a value of type ", code(mir.display_ty(ty))]),
    }
}

/// Constant `c`'s value, worked out by running it, with the program checked so far.
/// `Ok(None)` if what it runs needs a constant that isn't known yet: its types aren't all
/// known. Calls in types it needs that aren't known go in `found`.
pub(crate) fn work_out(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    c: som_ast::Id<som_ast::Const>,
    pointer_bytes: usize,
    found: &mut Vec<TypeCall>,
    broken: &[som_base::Span],
) -> Result<Option<som_typeck::ConstValue>, Stuck> {
    let (mut mir, inits) = 
        som_lower::lower_inits_around(ast, names, typed, &[c], broken).map_err(Stuck::Broken)?;
    mir.pointer_bytes = pointer_bytes;
    if mentions_unknown(&mir) {
        found.extend(mir.types.unknown_calls().iter().cloned());
        return Ok(None);
    }
    let mut errors = som_borrowcheck::check(&mir);
    if errors.is_empty() {
        errors = som_borrowcheck::split_coroutines(&mut mir);
    }
    if !errors.is_empty() {
        return Err(Stuck::Wrong(errors.into_iter().map(Error::Borrow).collect()));
    }
    let (values, errors) = som_comptime::evaluate(&mir, &inits);
    if !errors.is_empty() {
        return Err(Stuck::Wrong(errors.into_iter().map(Error::Comptime).collect()));
    }
    Ok(Some(match values.into_iter().next().flatten() {
        Some(som_mir::ConstKind::Int(n)) => som_typeck::ConstValue::Int(n),
        Some(som_mir::ConstKind::Bool(b)) => som_typeck::ConstValue::Bool(b),
        _ => som_typeck::ConstValue::Other,
    }))
}

/// How far into a type's parts [`mentions_unknown`] looks: a bound, so a type made of
/// itself can't recurse forever.
const MAX_TYPE_DEPTH: usize = 32;

/// Whether a function in `mir` has a type that isn't known: made of a constant still to be
/// worked out.
pub(crate) fn mentions_unknown(mir: &Mir) -> bool {
    fn unknown(mir: &Mir, ty: som_mir::TypeId, depth: usize) -> bool {
        depth < MAX_TYPE_DEPTH
            && match mir.types.get(ty) {
                som_mir::Ty::Error => true,
                t => (t.children().into_iter()).any(|child| unknown(mir, child, depth + 1)),
            }
    }
    mir.funcs.iter().any(|func| {
        unknown(mir, func.ret, 0)
            || func.params.iter().any(|&p| unknown(mir, p, 0))
            || (func.body.iter())
                .flat_map(|body| body.locals.iter())
                .any(|local| unknown(mir, local.ty, 0))
    })
}

/// Lowers the program, checking each instance of a function checked for each instance as
/// it's reached: its errors, each saying which instance, if any.
fn lower_instances(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    saved: &[Arc<som_lower::Saved>],
    how: How,
) -> Result<Lowered, Vec<Error>> {
    let lowered = match how {
        How::Whole | How::Save => {
            som_lower::lower_checked_with(ast, names, typed, saved, matches!(how, How::Save))
                .map(|(mir, instances, own)| (instances, Lowered { mir, own, apart: None }))
        }
        How::Part(part) => som_lower::lower_apart(ast, names, typed, saved, part).map(|a| {
            let apart = Apart { roots: a.roots, run: a.run, kept: a.kept, stale: a.stale };
            (a.instances, Lowered { mir: a.mir, own: None, apart: Some(apart) })
        }),
    };
    let mut seen = HashSet::new();
    let mut errors = Vec::new();
    let mut say = |name: &str, used_at: &som_base::Span, inner: Error| {
        // The same error in another instance, said once. By its text: the passes' errors
        // can't be compared.
        if seen.insert(format!("{inner:?}")) {
            errors.push(Error::InInstance {
                instance: name.to_string(),
                used_at: used_at.clone(),
                inner: Box::new(inner),
            });
        }
    };
    match lowered {
        Err(instances) => {
            for instance in instances {
                for error in instance.errors {
                    say(&instance.name, &instance.used_at, Error::Type(error));
                }
            }
        }
        Ok((instances, lowered)) => {
            // Each instance proven, with its parameters known: what's in its `@if`s.
            let regions = typed.region_spans(ast);
            for instance in &instances {
                let proven = som_prove::prove_instance(
                    ast,
                    names,
                    &instance.typed,
                    instance.func,
                    &instance.values,
                    &regions,
                );
                for error in proven {
                    say(&instance.name, &instance.used_at, Error::Prove(error));
                }
            }
            if errors.is_empty() {
                return Ok(lowered);
            }
        }
    }
    Err(errors)
}

/// The borrow checker's errors in every generic function with stand-ins for its parameters.
pub(crate) fn generic_borrow_errors(
    ast: &Ast,
    names: &Names,
    typed: &Typed,
    base: Option<&Mir>,
) -> Vec<BorrowError> {
    som_borrowcheck::check(&som_lower::lower_generic(ast, names, typed, base))
}

/// What could be written better or not at all in a program without errors: one with them may
/// not have been checked through.
fn lints(ast: &Ast, names: &Names, typed: &Typed) -> Vec<Warning> {
    let unseen = crate::unseen::Unseen::new(ast, typed);
    let (unseen, mut warnings) = (&unseen, Vec::new());
    std::thread::scope(|scope| {
        let unused = beside(scope, || crate::unused::find(ast, names, typed, unseen));
        let suspicious = beside(scope, || crate::suspicious::find(ast, names, typed));
        let shorter = beside(scope, || crate::shorter::find(ast, names, typed));
        let froms = beside(scope, || needless_froms(ast, typed));
        let hints = crate::signatures::find(ast, names, typed, unseen);
        warnings.extend(joined(unused).into_iter().map(Warning::Unused));
        warnings.extend(joined(suspicious).into_iter().map(Warning::Suspicious));
        warnings.extend(joined(shorter).into_iter().map(Warning::Shorter));
        warnings.extend(joined(froms));
        warnings.extend(hints.into_iter().map(Warning::Signature));
    });
    warnings
}

/// The borrow checker's errors: in `mir`, the program as it's used, and in every generic
/// function with stand-ins for its type parameters, used or not, so a value used after it's
/// moved in one is found where it's written. Each once: a function the program uses with a
/// type that moves gives the same error both ways.
pub(crate) fn borrow_errors(
    ast: &Ast,
    mir: &Mir,
    generics: Vec<BorrowError>,
) -> Vec<BorrowError> {
    // The standard library's functions, and their instances, were checked with it: generic
    // ones with stand-ins, as `lower_generic` does here for the program's.
    let precompiled: HashSet<&str> = (ast.modules.iter_with_ids())
        .filter(|&(m, _)| ast.is_precompiled(m))
        .flat_map(|(_, module)| module.files.iter().map(|f| f.identifier()))
        .collect();
    let mut errors = som_borrowcheck::check_where(mir, |func| {
        !precompiled.contains(func.span.source.identifier())
    });
    errors.extend(generics);
    // The same error both ways names its types differently, `V` and `String`, so it's
    // compared without them.
    let mut seen = HashSet::new();
    errors.retain(|e| {
        let key = match e {
            BorrowError::UseAfterMove {
                name,
                span,
                moved_at,
                ..
            } => format!("UseAfterMove {name} {span:?} {moved_at:?}"),
            BorrowError::MoveOutOfDrop { name, span, .. } => {
                format!("MoveOutOfDrop {name} {span:?}")
            }
            other => format!("{other:?}"),
        };
        seen.insert(key)
    });
    errors
}

/// What's wrong in a library's own functions, found when it's checked: proven, lowered with
/// each instance checked, borrow-checked, and what it runs while compiling run, as a
/// program's are. What it uses was checked when it was, and what it uses of that is lowered
/// where it's reached.
/// Its errors, if any; or else what it lowered, to be saved with it for the programs that
/// use it (see `som_lower`'s `cache`), having taken what `saved`, the libraries it uses,
/// lowered.
pub(crate) fn check_bodies(
    ast: &Ast,
    names: &Names,
    typed: &mut Typed,
    pointer_bytes: usize,
    saved: &[Arc<som_lower::Saved>],
) -> Result<som_lower::Saved, Vec<Error>> {
    let proven = som_prove::prove_all(ast, names, typed, false);
    typed.mark_fits(proven.fits);
    typed.mark_unproven(proven.unproven);
    let proved: Vec<Error> = (proven.errors.into_iter()).map(Error::Prove).collect();
    if !proved.is_empty() {
        return Err(proved);
    }
    // Its generic functions, with stand-ins for their types, are checked beside what's lowered of them.
    let of_generics = |typed: &Typed| generic_borrow_errors(ast, names, typed, None);
    let (lowered, generics) = std::thread::scope(|scope| {
        let types = &*typed;
        let generics = beside(scope, move || of_generics(types));
        let lowered = lower_instances(ast, names, types, saved, How::Save);
        (lowered, joined(generics))
    });
    let (lowered, generics) = match lowered {
        // Calls in types were left to work out: with them, all again.
        Ok(lowered) if !lowered.mir.types.unknown_calls().is_empty() => {
            let lowered = lower_rounds(ast, names, typed, pointer_bytes, saved, How::Save);
            (lowered, of_generics(typed))
        }
        lowered => (lowered, generics),
    };
    let Lowered { mut mir, own, .. } = lowered?;
    let mut errors = unchecked_on_gpu(&mir);
    errors.extend(borrow_errors(ast, &mir, generics).into_iter().map(Error::Borrow));
    if errors.is_empty() {
        errors.extend(som_borrowcheck::split_coroutines(&mut mir).into_iter().map(Error::Borrow));
    }
    // What's worked out while compiling, `@assert(…)` among it.
    if errors.is_empty() {
        mir.pointer_bytes = pointer_bytes;
        errors.extend(som_comptime::run(&mut mir, &|_| false).errors.into_iter().map(Error::Comptime));
    }
    match errors.is_empty() {
        true => Ok(own.unwrap_or_default()),
        false => Err(errors),
    }
}

/// What a `@draft` leaves to be checked in what a shader runs, which can't: each once, however many
/// shaders run it.
fn unchecked_on_gpu(mir: &Mir) -> Vec<Error> {
    let mut seen = HashSet::new();
    (mir.unchecked_on_gpu.iter())
        .filter(|(span, needs)| seen.insert((span.source.identifier().to_string(), span.start_offset, needs)))
        .map(|(span, needs)| {
            Error::Prove(som_prove::ProveError::UncheckedOnGpu { needs: needs.clone(), span: span.clone() })
        })
        .collect()
}

/// The files of the program's own code: not another package's, nor the standard library's.
/// A package checked as the program is its own library too, where `materials::kit` names
/// it, so its files are found by its name.
fn own_files(ast: &som_ast::Ast) -> std::collections::HashSet<&str> {
    let own: std::collections::HashSet<&str> = (ast.modules.iter_with_ids())
        .filter(|(id, _)| id.unit() == ast.unit)
        .map(|(_, module)| &*module.unit)
        .collect();
    (ast.modules.iter())
        .filter(|module| own.contains(&*module.unit))
        .flat_map(|module| module.files.iter().map(|f| f.identifier()))
        .collect()
}

/// The files of the program itself, or of the package that's checked: not of the packages it uses, which
/// [`own_files`] has too where they're checked with it.
fn program_files(ast: &som_ast::Ast) -> std::collections::HashSet<&str> {
    let Some(root) = ast.modules.iter().find(|module| module.name.is_empty()) else {
        return own_files(ast);
    };
    (ast.modules.iter())
        .filter(|module| module.unit == root.unit)
        .flat_map(|module| module.files.iter().map(|f| f.identifier()))
        .collect()
}

/// The program's own `From::from` calls whose argument would be converted without them, in
/// the order they're written: not those in another package's code, nor copies of it made for
/// the program's types.
fn needless_froms(ast: &som_ast::Ast, typed: &som_typeck::Typed) -> Vec<Warning> {
    let files = own_files(ast);
    let mut calls: Vec<_> = (typed.needless_froms())
        .filter(|&call| files.contains(ast.exprs.span(call).source.identifier()))
        .filter_map(|call| {
            let som_ast::Expr::Call { args, .. } = &ast.exprs[call] else {
                return None;
            };
            let (call, arg) = (
                ast.exprs.span(call).clone(),
                ast.exprs.span(args[0]).clone(),
            );
            let within = arg.start_offset > call.start_offset
                && arg.start_offset + arg.length < call.start_offset + call.length;
            within.then_some((call, arg))
        })
        .collect();
    calls.sort_by_key(|(call, _)| (call.source.identifier().to_string(), call.start_offset));
    calls.dedup_by_key(|(call, _)| (call.source.identifier().to_string(), call.start_offset));
    (calls.into_iter())
        .map(|(call, arg)| Warning::NeedlessFrom { call, arg })
        .collect()
}
