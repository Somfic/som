//! Types and patterns as they would be written in som.

use crate::*;

impl Ast {
    /// `expr` as written, to have `.member` put after it: in brackets unless it's read from
    /// as it is, so `(*s)[0]`'s object is `(*s)`, not `*s`, which `*s.len` would misread.
    /// The `self` of `.len` or `.[i]` is nothing, so `.len` is what's put after it: with an
    /// index after it, it's written `.`, `.[i]`.
    pub fn receiver_text(&self, expr: Id<Expr>) -> String {
        let text = self.exprs.span(expr).get_text();
        if *text == *"." {
            return String::new();
        }
        match self.exprs[expr] {
            Expr::Var(_)
            | Expr::Field { .. }
            | Expr::Index { .. }
            | Expr::Call { .. }
            | Expr::MethodCall { .. }
            | Expr::Int(_)
            | Expr::Float(_)
            | Expr::Bool(_)
            | Expr::Str(_)
            | Expr::Array(_) => text.to_string(),
            _ => format!("({text})"),
        }
    }

    /// A type annotation as it would be written in som.
    pub fn type_text(&self, id: Id<TypeExpr>) -> String {
        self.type_text_with(id, &|_| None)
    }

    /// A type annotation as it would be written in som, with what `expand` gives for a part
    /// of it written in its place: `string` for `test::return`.
    pub fn type_text_with(
        &self,
        id: Id<TypeExpr>,
        expand: &dyn Fn(Id<TypeExpr>) -> Option<Id<TypeExpr>>,
    ) -> String {
        if let Some(instead) = expand(id) {
            return self.type_text_with(instead, expand);
        }
        match &self.types[id] {
            TypeExpr::Unit => "()".into(),
            TypeExpr::Primitive(p) => p.name().to_string(),
            TypeExpr::Named { path, args } if args.is_empty() => path.to_string(),
            TypeExpr::Named { path, args } => {
                let args: Vec<String> = args.iter().map(|&a| self.type_text_with(a, expand)).collect();
                format!("{path}<{}>", args.join(", "))
            }
            TypeExpr::Any { path, args } if args.is_empty() => format!("any {path}"),
            TypeExpr::Any { path, args } => {
                let args: Vec<String> = args.iter().map(|&a| self.type_text_with(a, expand)).collect();
                format!("any {path}<{}>", args.join(", "))
            }
            TypeExpr::Pointer => "*".into(),
            TypeExpr::Infer => "_".into(),
            TypeExpr::PointerTo(to) => format!("*{}", self.type_text_with(*to, expand)),
            TypeExpr::Tuple { elements, names } => {
                let elements: Vec<String> = (elements.iter().enumerate())
                    .map(|(i, &e)| match names {
                        TupleNames::Named(names) => format!("{}: {}", names[i], self.type_text_with(e, expand)),
                        TupleNames::None | TupleNames::Any => self.type_text_with(e, expand),
                    })
                    .collect();
                format!("({})", elements.join(", "))
            }
            TypeExpr::Elements(element) => format!("[{}]", self.type_text_with(*element, expand)),
            TypeExpr::Reference {
                mutable,
                lifetime,
                to,
            } => {
                let lifetime = lifetime
                    .as_ref()
                    .map(|l| format!("'{l} "))
                    .unwrap_or_default();
                let mutability = if *mutable { "mut " } else { "" };
                // `&i32?` is an optional reference.
                let to = match &self.types[*to] {
                    TypeExpr::Optional(_) => format!("({})", self.type_text_with(*to, expand)),
                    _ => self.type_text_with(*to, expand),
                };
                format!("&{lifetime}{mutability}{to}")
            }
            TypeExpr::Array { element, len } => {
                format!("[{}; {}]", self.type_text_with(*element, expand), self.type_text_with(*len, expand))
            }
            TypeExpr::Int(n) => n.to_string(),
            TypeExpr::Bool(b) => b.to_string(),
            TypeExpr::ConstField { object, field } => {
                format!("{}.{}", self.type_text_with(*object, expand), field.name)
            }
            TypeExpr::Binary { op, lhs, rhs } => {
                // A sum inside a product keeps its parentheses.
                let side = |id: Id<TypeExpr>| match (&self.types[id], op) {
                    (TypeExpr::Binary { op: BinOp::Add, .. }, BinOp::Multiply) => {
                        format!("({})", self.type_text_with(id, expand))
                    }
                    _ => self.type_text_with(id, expand),
                };
                format!("{} {} {}", side(*lhs), op.symbol(), side(*rhs))
            }
            TypeExpr::Call { callee, args } => {
                let args: Vec<String> = args.iter().map(|&a| self.type_text_with(a, expand)).collect();
                format!("@{callee}({})", args.join(", "))
            }
            TypeExpr::Slice { element, mutable } => {
                let mutability = if *mutable { "mut " } else { "" };
                format!("&{mutability}[{}]", self.type_text_with(*element, expand))
            }
            // `fn() -> i32?` returns an optional.
            TypeExpr::Optional(inner) => match &self.types[*inner] {
                TypeExpr::Fn { .. } => format!("({})?", self.type_text_with(*inner, expand)),
                _ => format!("{}?", self.type_text_with(*inner, expand)),
            },
            TypeExpr::Failable { ok, errors } => {
                let ok = match &self.types[*ok] {
                    TypeExpr::Unit => String::new(),
                    TypeExpr::Fn { .. } => format!("({})", self.type_text_with(*ok, expand)),
                    _ => self.type_text_with(*ok, expand),
                };
                let errors = match errors.as_deref() {
                    None => String::new(),
                    Some([one]) => self.type_text_with(*one, expand),
                    Some(many) => {
                        let many: Vec<String> = many.iter().map(|&e| self.type_text_with(e, expand)).collect();
                        format!("({})", many.join(", "))
                    }
                };
                format!("{ok}!{errors}")
            }
            TypeExpr::Fn { params, returns } => {
                let params: Vec<String> = params.iter().map(|&p| self.type_text_with(p, expand)).collect();
                let returns = returns
                    .map(|r| format!(" -> {}", self.type_text_with(r, expand)))
                    .unwrap_or_default();
                format!("fn({}){returns}", params.join(", "))
            }
        }
    }

    /// A pattern as it would be written.
    pub fn pattern_text(&self, id: Id<Pattern>) -> String {
        match &self.patterns[id] {
            Pattern::Wildcard => "_".into(),
            Pattern::Binding { name, mutable } => {
                format!("{}{name}", if *mutable { "mut " } else { "" })
            }
            Pattern::Int(n) => n.to_string(),
            Pattern::Bool(b) => b.to_string(),
            Pattern::Str(s) => format!("{s:?}"),
            Pattern::None => "none".into(),
            Pattern::Failed(inner) => match self.patterns[*inner] {
                Pattern::Either(_) => format!("fail ({})", self.pattern_text(*inner)),
                _ => format!("fail {}", self.pattern_text(*inner)),
            },
            Pattern::Either(each) => {
                let each: Vec<String> = each.iter().map(|&p| self.pattern_text(p)).collect();
                each.join(" | ")
            }
            Pattern::Variant { path, fields } => match fields {
                PatternFields::Unit => path.to_string(),
                PatternFields::Tuple(fields) => {
                    let fields: Vec<String> =
                        fields.iter().map(|&f| self.pattern_text(f)).collect();
                    format!("{path}({})", fields.join(", "))
                }
                PatternFields::Named { fields, rest } => {
                    // `(a, b)` or `(w: a, ..)`: a tuple's, its fields numbered or named.
                    let tuple = path.segments.len() == 2
                        && *path.segments[0].name == *som_lang::PRELUDE_MODULE
                        && som_lang::LangStruct::from_name(&path.segments[1].name)
                            .is_some_and(|l| som_lang::LangStruct::TUPLES.contains(&l));
                    let mut parts: Vec<String> = (fields.iter())
                        .map(|(name, p)| match tuple && name.name.starts_with(|c: char| c.is_ascii_digit()) {
                            true => self.pattern_text(*p),
                            false => format!("{name}: {}", self.pattern_text(*p)),
                        })
                        .collect();
                    if *rest {
                        parts.push("..".into());
                    }
                    match tuple {
                        true => format!("({})", parts.join(", ")),
                        false => format!("{path} {{ {} }}", parts.join(", ")),
                    }
                }
            },
        }
    }
}
