//! What the parser writes for what's short for it: `@parallel for`, `@task f(x)`.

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
        Expr::Call {
            callee: self.std_path(module, function, span),
            owner_args: Vec::new(),
            type_args: Vec::new(),
            args,
        }
    }

    /// `som::<module>::<name>`, which this module now knows.
    pub(crate) fn std_path(&mut self, module: &str, name: &str, span: &Span) -> Path {
        let path = |segments: &[&str]| Path {
            segments: (segments.iter())
                .map(|&name| Ident {
                    name: name.into(),
                    span: span.clone(),
                })
                .collect(),
            variant: None,
        };
        let library = som_lang::PRELUDE_MODULE;
        self.ast.modules[self.module]
            .block_uses
            .push(path(&[library, module]));
        path(&[library, module, name])
    }
}
