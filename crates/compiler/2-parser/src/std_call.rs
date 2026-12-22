//! Calls the parser writes for what's short for them: `@parallel for`, `@task f(x)`.

use som_ast::{Expr, Id, Ident, Path, Span};

use crate::Parser;

impl Parser<'_> {
    /// `som::<module>::<function>(args)`, all of it at `span`. The program doesn't have to `use`
    /// the module.
    pub(crate) fn std_call(
        &mut self,
        module: &str,
        function: &str,
        args: Vec<Id<Expr>>,
        span: &Span,
    ) -> Expr {
        let part = |name: &str| Ident {
            name: name.into(),
            span: span.clone(),
        };
        let path = |segments: &[&str]| Path {
            segments: segments.iter().map(|name| part(name)).collect(),
            variant: None,
        };
        let library = som_lang::PRELUDE_MODULE;
        self.ast.modules[self.module]
            .block_uses
            .push(path(&[library, module]));
        Expr::Call {
            callee: path(&[library, module, function]),
            owner_args: Vec::new(),
            type_args: Vec::new(),
            args,
        }
    }
}
