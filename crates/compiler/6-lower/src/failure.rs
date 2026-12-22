use som_ast::Span;
use som_lang::{Builtin, FailureField, LangFunc, LangStruct, LocationField};
use som_mir::*;
use som_resolve::{DefId, DefKind};

use super::instances::internal_function;
use super::{FnBuilder, Lowerer};

const FAILED: &str = "som::failed";
const OVERFLOWED: &str = "som::overflowed";

impl Lowerer<'_> {
    /// What `@fail` and `@impossible` call with a `Failure`: the standard library's
    /// `print_failure`, then its `halt`.
    pub(super) fn create_failed(&mut self) -> Option<FuncId> {
        if let Some(failed) = self.failed {
            return failed;
        }
        let failed = self.make_failed(FAILED);
        if let Some(id) = failed {
            self.mir.fail = Some(id);
        }
        self.failed = Some(failed);
        failed
    }

    /// The same as `failed`, for overflow: tracking where it was called from leaves it out.
    pub(super) fn create_overflowed(&mut self) -> Option<FuncId> {
        if let Some(overflowed) = self.overflowed {
            return overflowed;
        }
        let overflowed = self.make_failed(OVERFLOWED);
        self.mir.overflowed = overflowed;
        self.overflowed = Some(overflowed);
        overflowed
    }

    fn make_failed(&mut self, name: &str) -> Option<FuncId> {
        let def = self.names.lang_struct(LangStruct::Failure)?;
        let DefKind::Func(print) = self.names.def(self.names.lang_func(LangFunc::PrintFailure)?).kind else {
            return None;
        };
        let DefKind::Func(halt) = self.names.def(self.names.lang_func(LangFunc::Halt)?).kind else {
            return None;
        };
        let failure = self.mir.types.intern(Ty::Struct(def, Vec::new()));
        let by_ref = self.mir.types.intern(Ty::Ref {
            mutable: false,
            to: failure,
        });
        let unit = self.mir.types.unit;
        let span = self.names.def(def).span.clone();
        let function = internal_function(name.into(), vec![failure], unit, span.clone());
        let id = self.mir.funcs.alloc(function);
        let print = self.instance(print, Vec::new());
        let halt = self.instance(halt, Vec::new());
        let body = failed_body([unit, failure, by_ref], print, halt, span);
        self.mir.funcs[id].body = Some(body);
        Some(id)
    }
}

/// `print(&failure)`, then `halt()`.
fn failed_body(
    [unit, failure, by_ref]: [TypeId; 3],
    print: FuncId,
    halt: FuncId,
    span: Span,
) -> Body {
    let mut locals = Arena::new();
    let local = |locals: &mut Arena<LocalDecl>, ty, name: Option<&str>| {
        locals.alloc(LocalDecl {
            ty,
            name: name.map(str::to_string),
            mutable: false,
            span: span.clone(),
        })
    };
    local(&mut locals, unit, None);
    let param = local(&mut locals, failure, Some("failure"));
    let statement = |kind| Statement {
        kind,
        span: span.clone(),
        reads: Vec::new(),
    };
    let mut stmts = Vec::new();
    let reference = local(&mut locals, by_ref, None);
    stmts.push(statement(StatementKind::Assign(
        Place::local(reference),
        Rvalue::Ref {
            mutable: false,
            place: Place::local(param),
        },
    )));
    let called = local(&mut locals, unit, None);
    stmts.push(statement(StatementKind::Assign(
        Place::local(called),
        Rvalue::Call {
            func: print,
            args: vec![Operand::Copy(Place::local(reference))],
        },
    )));
    let halted = local(&mut locals, unit, None);
    stmts.push(statement(StatementKind::Assign(
        Place::local(halted),
        Rvalue::Call {
            func: halt,
            args: Vec::new(),
        },
    )));
    let mut blocks = Arena::new();
    blocks.alloc(Block {
        stmts,
        terminator: Terminator {
            kind: TerminatorKind::Unreachable,
            span: span.clone(),
        },
    });
    Body {
        locals,
        arg_count: 1,
        outs: Vec::new(),
        two_phase: Vec::new(),
        blocks,
    }
}

fn constant(kind: ConstKind, ty: TypeId) -> Operand {
    Operand::Const(Const { kind, ty })
}

impl FnBuilder<'_, '_> {
    /// Whether the program is built with `--check-proofs`: not for the GPU, which can't stop.
    pub(super) fn checking_proofs(&self) -> bool {
        self.l.proofs && !self.l.gpu()
    }

    /// `text` as a `string`, where there's one to say it with.
    pub(super) fn text_operand(&mut self, text: String) -> Option<Operand> {
        let string = self.l.names.lang_struct(LangStruct::String)?;
        let string = self.l.mir.types.intern(Ty::Struct(string, Vec::new()));
        Some(Operand::Const(Const {
            kind: ConstKind::Str(text),
            ty: string,
        }))
    }

    /// With `--check-proofs`: goes on if `holds`, and otherwise stops the program (as an overflow
    /// does, which no standard-library function takes a caller for), saying the
    /// prover was wrong about `what`, which it relied on.
    pub(super) fn assert_proven(&mut self, holds: Operand, what: String, span: Span) {
        let Some(failed) = self.l.overflowed() else {
            return;
        };
        let (fine, broken) = (self.new_block(), self.new_block());
        self.terminate(
            TerminatorKind::Branch {
                condition: holds,
                then: fine,
                otherwise: broken,
            },
            span.clone(),
        );
        self.current = broken;
        let message = self.text_operand(format!(
            "--check-proofs: the prover showed {what}, and it doesn't hold"
        ));
        self.fail_with(Some(failed), message, span);
        self.current = fine;
    }

    /// With `--check-proofs`, where function `func` starts: stops the program unless each of
    /// its `@require`s holds, which the prover showed at every call.
    pub(super) fn assert_requires(&mut self, func: som_ast::Id<som_ast::Func>) {
        if !self.checking_proofs() {
            return;
        }
        let ast = self.l.ast;
        let mut clauses: Vec<_> = ast.funcs[func].requires.iter().collect();
        // A method implementing a trait's has its `@require`s too, written for any type
        // implementing it: `Self` is this one, and the trait method's parameters are this one's.
        if let Some(declared) = self.declared_in_trait(func)
            && !ast.funcs[declared].requires.is_empty()
            && let Some(&first) = self.l.names.params(func).first()
            && let Some(own) = self.bindings.get(&first).copied()
        {
            let target = match *self.l.mir.types.get(self.locals[own].ty) {
                Ty::Ref { to, .. } => to,
                _ => self.locals[own].ty,
            };
            // The `Self` the trait method's own signature names.
            let signature = self.l.typed.func(declared).params.first().copied();
            let named = signature.map(|p| match *self.l.typed.ty(p) {
                som_typeck::Ty::Ref { to, .. } => to,
                _ => p,
            });
            if let Some(som_typeck::Ty::Param(trait_self)) = named.map(|t| self.l.typed.ty(t).clone()) {
                self.subst.bind(trait_self, target);
            }
            let theirs = self.l.names.params(declared).to_vec();
            let ours = self.l.names.params(func).to_vec();
            for (theirs, ours) in theirs.into_iter().zip(ours) {
                if let Some(&local) = self.bindings.get(&ours) {
                    self.bindings.insert(theirs, local);
                }
            }
            clauses.extend(ast.funcs[declared].requires.iter());
        }
        for clause in clauses {
            if !runs(ast, clause.condition) {
                continue;
            }
            let holds = self.condition(clause.condition);
            let span = ast.exprs.span(clause.condition).clone();
            let what = format!(
                "every call of `{}` meets `@require {}`",
                ast.funcs[func].name.name,
                span.get_text()
            );
            self.assert_proven(holds, what, span);
        }
    }

    /// For a method implementing a trait's: the trait's method, and the `Self` it's written
    /// with. The trait, or one it builds on, is the one that declares it.
    fn declared_in_trait(&self, func: som_ast::Id<som_ast::Func>) -> Option<som_ast::Id<som_ast::Func>> {
        let block = self.l.names.impl_of(func)?;
        let DefKind::Trait(t) = self.l.names.def(self.l.names.impls[block].trait_?).kind else {
            return None;
        };
        let supers = (self.l.names.supers(t).iter()).filter_map(|&s| match self.l.names.def(s).kind {
            DefKind::Trait(t) => Some(t),
            _ => None,
        });
        std::iter::once(t).chain(supers).find_map(|t| {
            (self.l.ast.traits[t].methods.iter().copied()).find(|&m| self.l.ast.same_method(m, func))
        })
    }

    /// With `--check-proofs`, where function `func` gives what's in `RETURN`: stops the program
    /// unless each of its `@contract`s holds of it, which the prover showed. Not of what gives a
    /// failure or nothing, which `result` doesn't stand for.
    pub(super) fn assert_ensures(&mut self, func: som_ast::Id<som_ast::Func>, span: Span) {
        if !self.checking_proofs() || self.closure.is_some() {
            return;
        }
        let ast = self.l.ast;
        let Some(result) = self.l.names.result_of(func) else {
            return;
        };
        let ret = self.locals[RETURN].ty;
        if self.outcome_inner(ret).is_some() || matches!(self.l.mir.types.get(ret), Ty::Optional(_)) {
            return;
        }
        self.bindings.insert(result, RETURN);
        for clause in &ast.funcs[func].ensures {
            if !runs(ast, clause.condition) {
                continue;
            }
            let holds = self.condition(clause.condition);
            let what = format!(
                "`{}` gives what `@contract {}` says",
                ast.funcs[func].name.name,
                ast.exprs.span(clause.condition).get_text()
            );
            self.assert_proven(holds, what, span.clone());
        }
    }

    /// Tells `print_failure` what failed, `message` (`None` for
    /// `@impossible`), and where, then stops the program.
    pub(super) fn fail(&mut self, message: Option<Operand>, span: Span) {
        let failed = self.l.failed();
        self.fail_with(failed, message, span);
    }

    /// `fail`, calling `failed`.
    pub(super) fn fail_with(&mut self, failed: Option<FuncId>, message: Option<Operand>, span: Span) {
        if let Some(failed) = failed
            && let Some(location) = self.l.names.lang_struct(LangStruct::Location)
            && let Some(failure) = self.l.names.lang_struct(LangStruct::Failure)
        {
            let at = self.location(location, &span);
            let value = self.failure(failure, message, at, &span);
            let unit = self.l.mir.types.unit;
            let called = self.temp(unit, span.clone());
            let call = Rvalue::Call {
                func: failed,
                args: vec![Operand::Move(Place::local(value))],
            };
            self.assign(Place::local(called), call, span.clone());
        }
        self.terminate(TerminatorKind::Unreachable, span);
        self.current = self.new_block();
    }

    fn location(&mut self, location: DefId, span: &Span) -> Local {
        let file = std::path::Path::new(span.source.identifier())
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let named = |func: Option<Id<som_ast::Func>>| match func {
            Some(func) => self.l.ast.funcs[func].name.name.to_string(),
            None => Builtin::Const.name().to_string(),
        };
        // A closure by the function it's written in: `a closure in smoothed`.
        let function = match self.closure {
            Some(closure) => format!("a closure in {}", named(self.l.closure_sig(closure).owner)),
            None => named(self.func),
        };
        self.lang_struct_value(location, span, |name, ty| {
            let kind = match LocationField::from_name(name) {
                Some(LocationField::File) => ConstKind::Str(file.clone()),
                Some(LocationField::Line) => ConstKind::Int(span.start.line as i128),
                Some(LocationField::Column) => ConstKind::Int(span.start.col as i128),
                Some(LocationField::Function) => ConstKind::Str(function.clone()),
                None => ConstKind::Zeroed,
            };
            constant(kind, ty)
        })
    }

    fn failure(
        &mut self,
        failure: DefId,
        message: Option<Operand>,
        at: Local,
        span: &Span,
    ) -> Local {
        let impossible = message.is_none();
        let mut message = message;
        self.lang_struct_value(failure, span, |name, ty| {
            match FailureField::from_name(name) {
                Some(FailureField::Message) => message.take().unwrap_or_else(|| {
                    let reached = format!("reached {}", Builtin::Impossible.name());
                    constant(ConstKind::Str(reached), ty)
                }),
                Some(FailureField::At) => Operand::Move(Place::local(at)),
                Some(FailureField::Impossible) => constant(ConstKind::Bool(impossible), ty),
                None => constant(ConstKind::Zeroed, ty),
            }
        })
    }

    /// A temporary holding a value of the standard library's non-generic struct `def`, with
    /// `field` giving each field from its name and type.
    fn lang_struct_value(
        &mut self,
        def: DefId,
        span: &Span,
        mut field: impl FnMut(&str, TypeId) -> Operand,
    ) -> Local {
        let ty = self.l.mir.types.intern(Ty::Struct(def, Vec::new()));
        let fields = (self.l.mir.struct_def(def, &[]).fields.iter())
            .map(|(name, ty)| field(name, *ty))
            .collect();
        let value = self.temp(ty, span.clone());
        let built = Rvalue::Struct {
            ty,
            variant: None,
            fields,
        };
        self.assign(Place::local(value), built, span.clone());
        value
    }
}

/// Whether the condition `expr` of a `@require` or `@contract` can be worked out as the
/// program runs: not one that says something of each of a collection's items, `each`.
fn runs(ast: &som_ast::Ast, expr: som_ast::Id<som_ast::Expr>) -> bool {
    let mut runs = !matches!(ast.exprs[expr], som_ast::Expr::Each(_));
    ast.exprs[expr].for_each_child(|child| {
        runs &= match child {
            som_ast::Child::Expr(e) => runs_expr(ast, e),
            som_ast::Child::Stmt(_) => false,
        }
    });
    runs
}

fn runs_expr(ast: &som_ast::Ast, expr: som_ast::Id<som_ast::Expr>) -> bool {
    runs(ast, expr)
}
