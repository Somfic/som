//! The bodies of the standard library's functions that the compiler writes as one value.

use som_mir::*;

use super::Lowerer;

impl Lowerer<'_> {
    /// Makes `func`'s body give what `value` makes of its parameters and the type it gives.
    pub(super) fn gives(&mut self, func: FuncId, value: impl FnOnce(Vec<Operand>, TypeId) -> Rvalue) {
        let span = self.mir.funcs[func].span.clone();
        let (params, ret) = (&self.mir.funcs[func].params, self.mir.funcs[func].ret);
        let mut locals = Arena::new();
        for &ty in std::iter::once(&ret).chain(params) {
            locals.alloc(LocalDecl {
                ty,
                name: None,
                mutable: false,
                span: span.clone(),
                fixed: false,
            });
        }
        let args = (1..=params.len())
            .map(|i| Operand::Copy(Place::local(Id::new(i))))
            .collect();
        let mut blocks = Arena::new();
        blocks.alloc(Block {
            stmts: vec![Statement {
                kind: StatementKind::Assign(Place::local(RETURN), value(args, ret)),
                span: span.clone(),
                reads: Vec::new(),
            }],
            terminator: Terminator {
                kind: TerminatorKind::Return,
                span,
            },
        });
        let body = Body {
            locals,
            arg_count: params.len(),
            outs: Vec::new(),
            two_phase: Vec::new(),
            moved_into: Vec::new(),
            blocks,
        };
        self.mir.funcs[func].body = Some(body);
    }
}
