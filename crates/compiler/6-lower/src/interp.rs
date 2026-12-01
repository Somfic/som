use som_ast::{BinOp, Expr, Func, Id, Part, Span};
use som_lang::{LangStruct, LangTrait};
use som_mir::*;
use som_resolve::DefKind;

use super::FnBuilder;

/// The standard library's `string` methods that interpolation calls: one making a string of
/// a length, and one writing each kind of part into it.
const MAKE: &str = "interpolated";
const WRITE_PIECE: &str = "write_piece";
const WRITE_SHOWN: &str = "write_shown";

/// A value to show, borrowed: the reference, the type it's shown as, and its length.
struct Shown {
    lent: Local,
    ty: TypeId,
    len: Local,
}

impl FnBuilder<'_, '_> {
    /// `"total: {n}"`: one `string`, made at its full length. Each value is borrowed and
    /// measured with `Display::display_len`; the string is made from the sum and the pieces'
    /// lengths; then the pieces are copied in and the values written, in order.
    pub(super) fn interpolated(&mut self, expr: Id<Expr>, parts: &[Part]) -> Rvalue {
        let span = self.span(expr);
        let string_ty = self.expr_ty(expr);
        // Temporaries holding values made here, `xs.get(1)`, end once they're written, and
        // the borrows they hold with them.
        let first_new = self.locals.slots();
        let mut fresh = Vec::new();
        let mut written: i128 = 0;
        let mut shown = Vec::new();
        for &part in parts {
            match part {
                Part::Text(piece) => {
                    if let Expr::Str(piece) = &self.l.ast.exprs[piece] {
                        written += piece.len() as i128;
                    }
                }
                Part::Value(value) => {
                    // `"{letters.map(f)}"`: what the iterator collects into, held while it's
                    // written.
                    let place = match self.operand_if_converted(value) {
                        Some(Operand::Move(place) | Operand::Copy(place)) => place,
                        Some(Operand::Const(_)) => unreachable!("a call's result is in a local"),
                        None => self.place(value),
                    };
                    if place.local.index() >= first_new && self.locals[place.local].name.is_none() {
                        fresh.push(place.local);
                    }
                    shown.push(self.measure(value, place, &span));
                }
            }
        }

        let out = self.make_string(string_ty, written, &shown, &span);
        self.fill(out, string_ty, parts, shown, &span);
        // A value that's dropped is the statement's to drop; one that copies just ends.
        for temp in fresh {
            if self.l.drop_glue(self.locals[temp].ty).is_none() {
                self.push(StatementKind::StorageDead(temp), span.clone());
            }
        }
        Rvalue::Use(Operand::Move(Place::local(out)))
    }

    /// `value` as converted where it's used, if it is.
    fn operand_if_converted(&mut self, value: Id<Expr>) -> Option<Operand> {
        self.typed.conversion(value)?;
        Some(self.operand(value))
    }

    fn string_method(&self, name: &str) -> Id<Func> {
        let names = self.l.names;
        let text = (names.lang_struct(LangStruct::String))
            .expect("checked: the standard library has `string`");
        let def = (names.method(text, name)).expect("the standard library's `string` has it");
        match names.def(def).kind {
            DefKind::Func(func) => func,
            _ => unreachable!("methods are functions"),
        }
    }

    /// `value`, at `place`, borrowed through any references to what they refer to.
    fn measure(&mut self, value: Id<Expr>, mut place: Place, span: &Span) -> Shown {
        let display_len = self.l.lang_property(LangTrait::Display);
        let mut ty = match self.typed.conversion(value).is_some() {
            true => self.place_ty(&place),
            false => self.expr_ty(value),
        };
        while let Ty::Ref { to, .. } = *self.l.mir.types.get(ty) {
            place = place.project(Projection::Deref);
            ty = to;
        }
        let lent = self.borrow_temp(place, false, ty, span.clone());
        let measure = self.l.instance(display_len, vec![ty]);
        let len = self.temp(self.l.mir.types.usize, span.clone());
        let call = Rvalue::Call {
            func: measure,
            args: vec![Operand::Copy(Place::local(lent))],
        };
        self.assign(Place::local(len), call, span.clone());
        Shown { lent, ty, len }
    }

    /// The string, made at the length of the pieces, `written`, and of each value.
    fn make_string(
        &mut self,
        string_ty: TypeId,
        written: i128,
        shown: &[Shown],
        span: &Span,
    ) -> Local {
        let usize = self.l.mir.types.usize;
        let total = self.temp(usize, span.clone());
        let pieces = self.constant(ConstKind::Int(written), usize);
        self.assign(Place::local(total), Rvalue::Use(pieces), span.clone());
        for value in shown {
            let sum = Rvalue::Binary {
                op: BinOp::Add,
                lhs: Operand::Copy(Place::local(total)),
                rhs: Operand::Copy(Place::local(value.len)),
            };
            self.assign(Place::local(total), sum, span.clone());
        }
        let out = self.temp(string_ty, span.clone());
        let make = Rvalue::Call {
            func: self.l.instance(self.string_method(MAKE), Vec::new()),
            args: vec![Operand::Copy(Place::local(total))],
        };
        self.assign(Place::local(out), make, span.clone());
        out
    }

    /// Writes the parts into `out`, in order: `at` is where the next one goes.
    fn fill(
        &mut self,
        out: Local,
        string_ty: TypeId,
        parts: &[Part],
        shown: Vec<Shown>,
        span: &Span,
    ) {
        let (write_piece, write_shown) = (
            self.string_method(WRITE_PIECE),
            self.string_method(WRITE_SHOWN),
        );
        let usize = self.l.mir.types.usize;
        let lent_out = self.borrow_temp(Place::local(out), false, string_ty, span.clone());
        let at = self.temp(usize, span.clone());
        let zero = self.constant(ConstKind::Int(0), usize);
        self.assign(Place::local(at), Rvalue::Use(zero), span.clone());
        let mut values = shown.into_iter();
        for &part in parts {
            let call = match part {
                Part::Text(piece) => Rvalue::Call {
                    func: self.l.instance(write_piece, Vec::new()),
                    args: vec![
                        Operand::Copy(Place::local(lent_out)),
                        Operand::Copy(Place::local(at)),
                        self.operand(piece),
                    ],
                },
                Part::Value(_) => {
                    let value = values.next().expect("one for each value");
                    Rvalue::Call {
                        func: self.l.instance(write_shown, vec![value.ty]),
                        args: vec![
                            Operand::Copy(Place::local(lent_out)),
                            Operand::Copy(Place::local(at)),
                            Operand::Move(Place::local(value.lent)),
                            Operand::Copy(Place::local(value.len)),
                        ],
                    }
                }
            };
            self.assign(Place::local(at), call, span.clone());
        }
        self.push(StatementKind::StorageDead(lent_out), span.clone());
    }
}
