//! The standard library's functions on raw memory that the compiler writes: each is an intrinsic,
//! given what the function is.

use som_ast::Span;
use som_mir::*;

use super::Lowerer;

impl Lowerer<'_> {
    /// The body of `func`: `intrinsic` of its parameters.
    pub(super) fn intrinsic_body(&self, func: FuncId, intrinsic: Intrinsic, span: Span) -> Body {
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
                kind: StatementKind::Assign(
                    Place::local(RETURN),
                    Rvalue::Intrinsic { intrinsic, args, ty: ret },
                ),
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
            arg_count: params.len(),
            outs: Vec::new(),
            two_phase: Vec::new(),
            moved_into: Vec::new(),
            blocks,
        }
    }
}
