//! MIR as text, close to Rust's MIR dumps.

use som_lang::Builtin;
use std::fmt::{self, Display, Write};

use crate::*;

impl Mir {
    /// As it would be written in som.
    pub fn display_ty(&self, ty: TypeId) -> String {
        self.show_ty(ty, false)
    }

    /// What `mem::type_id` is made of: `display_ty`, with each struct's definition told apart
    /// too, since two closures are both `closure`. It has no `TypeId` in it, since those differ
    /// from one lowering to the next, so the same type gives the same text in the program and in
    /// the code run while compiling.
    pub fn type_key(&self, ty: TypeId) -> String {
        self.show_ty(ty, true)
    }

    /// `type_key` as a number: FNV-1a, 64 bits. Two types could share one, but it takes about
    /// four billion types for that to be likely.
    pub fn type_id(&self, ty: TypeId) -> u64 {
        (self.type_key(ty).bytes()).fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
    }

    fn show_ty(&self, ty: TypeId, unique: bool) -> String {
        match self.types.get(ty) {
            Ty::Struct(def, args) if unique => {
                let s = self.struct_def(*def, args);
                let name = s.name.split('<').next().unwrap_or(&s.name);
                let args: Vec<String> = args.iter().map(|&a| self.show_ty(a, true)).collect();
                format!("{name}#{}<{}>", def.index(), args.join(", "))
            }
            Ty::Struct(def, args) => self.struct_def(*def, args).name.clone(),
            Ty::Ref { mutable, to } => {
                let mutability = if *mutable { "mut " } else { "" };
                // `&i32?` is an optional reference.
                match self.types.get(*to) {
                    Ty::Str => "str".into(),
                    Ty::Optional(_) => format!("&{mutability}({})", self.show_ty(*to, unique)),
                    Ty::Slice(element) => format!("&{mutability}[{}]", self.show_ty(*element, unique)),
                    _ => format!("&{mutability}{}", self.show_ty(*to, unique)),
                }
            }
            // `fn() -> i32?` returns an optional.
            Ty::Optional(inner) => match self.types.get(*inner) {
                Ty::Fn { .. } => format!("({})?", self.show_ty(*inner, unique)),
                _ => format!("{}?", self.show_ty(*inner, unique)),
            },
            Ty::Array { element, len } => {
                format!("[{}; {}]", self.show_ty(*element, unique), self.types.len(*len))
            }
            Ty::Value(value) => value.to_string(),
            Ty::Slice(element) => format!("[{}]", self.show_ty(*element, unique)),
            Ty::Fn { params, ret } => {
                let params: Vec<String> = params.iter().map(|&p| self.show_ty(p, unique)).collect();
                format!("fn({}) -> {}", params.join(", "), self.show_ty(*ret, unique))
            }
            // A function's own type, holding nothing: MIR has no names for definitions.
            Ty::FnItem(def, _) => format!("{{fn {}}}", def.index()),
            Ty::Error => "{unknown}".into(),
            Ty::Unit => "()".into(),
            Ty::Bool => "bool".into(),
            Ty::Char => "char".into(),
            Ty::Str => "str".into(),
            Ty::CStr => "cstr".into(),
            Ty::Int(int) => int.name().to_string(),
            Ty::Float(float) => float.name().to_string(),
            Ty::Pointer => "*".into(),
            Ty::Ptr(to) => format!("*{}", self.show_ty(*to, unique)),
            Ty::PtrSlice(element) => format!("*[{}]", self.show_ty(*element, unique)),
            // Only where a generic function is lowered with stand-ins for the borrow checker:
            // `I::Item` of `I`'s stand-in, which implements nothing.
            Ty::Assoc { base, index, .. } => format!("{}::{index}", self.show_ty(*base, unique)),
            // A closure's type is a struct in MIR.
            Ty::Param(_)
            | Ty::Var(_)
            | Ty::Add(..)
            | Ty::Mul(..)
            | Ty::Call(..)
            | Ty::Closure(..)
            | Ty::Any(..) => {
                unreachable!("MIR only has concrete types")
            }
        }
    }

    pub fn display_func(&self, id: FuncId) -> String {
        let mut out = String::new();
        self.write_func(&mut out, self.func(id)).unwrap();
        out
    }

    fn write_func(&self, out: &mut String, func: &Function) -> fmt::Result {
        let Some(body) = &func.body else {
            let mut params: Vec<String> = func.params.iter().map(|&p| self.display_ty(p)).collect();
            if func.variadic {
                params.push("...".into());
            }
            let link = func.link_name.as_deref().unwrap_or("?");
            return writeln!(
                out,
                "extern fn {}({}) -> {}; // links `{link}`",
                func.name,
                params.join(", "),
                self.display_ty(func.ret)
            );
        };

        let params: Vec<String> = body
            .args()
            .map(|l| format!("{l}: {}", self.display_ty(body.local(l).ty)))
            .collect();
        writeln!(
            out,
            "fn {}({}) -> {} {{",
            func.name,
            params.join(", "),
            self.display_ty(func.ret)
        )?;

        for (id, local) in body.locals.iter_with_ids() {
            let mutability = if local.mutable { "mut " } else { "" };
            write!(
                out,
                "    let {mutability}{}: {};",
                id,
                self.display_ty(local.ty)
            )?;
            if let Some(name) = &local.name {
                write!(out, " // {name}")?;
            }
            writeln!(out)?;
        }

        for (id, block) in body.blocks.iter_with_ids() {
            writeln!(out, "\n    {id}: {{")?;
            for stmt in &block.stmts {
                writeln!(out, "        {};", self.display_stmt(&stmt.kind))?;
            }
            writeln!(
                out,
                "        {};",
                self.display_terminator(&block.terminator.kind)
            )?;
            writeln!(out, "    }}")?;
        }
        writeln!(out, "}}")
    }

    fn display_stmt(&self, stmt: &StatementKind) -> String {
        match stmt {
            StatementKind::Assign(place, rvalue) => {
                format!("{place} = {}", self.display_rvalue(rvalue))
            }
            StatementKind::StorageLive(local) => format!("StorageLive({local})"),
            StatementKind::StorageDead(local) => format!("StorageDead({local})"),
            StatementKind::Drop { place, glue, flag } => {
                let glue = &self.funcs[*glue].name;
                match flag {
                    Some(flag) => format!("Drop({place}, {glue}) if {flag}"),
                    None => format!("Drop({place}, {glue})"),
                }
            }
        }
    }

    fn display_terminator(&self, terminator: &TerminatorKind) -> String {
        match terminator {
            TerminatorKind::Goto(block) => format!("goto -> {block}"),
            TerminatorKind::Branch {
                condition,
                then,
                otherwise,
            } => {
                format!(
                    "branch({}) -> [true: {then}, false: {otherwise}]",
                    self.display_operand(condition)
                )
            }
            TerminatorKind::Return => "return".into(),
            TerminatorKind::Unreachable => "unreachable".into(),
        }
    }

    fn display_rvalue(&self, rvalue: &Rvalue) -> String {
        match rvalue {
            Rvalue::Use(op) => self.display_operand(op),
            Rvalue::Ref { mutable, place } => {
                format!("&{}{place}", if *mutable { "mut " } else { "" })
            }
            Rvalue::Binary { op, lhs, rhs } => format!(
                "{op:?}({}, {})",
                self.display_operand(lhs),
                self.display_operand(rhs)
            ),
            Rvalue::Not(op) => format!("Not({})", self.display_operand(op)),
            Rvalue::Overflows { op, lhs, rhs } => format!(
                "Overflows({} {} {})",
                self.display_operand(lhs),
                op.symbol(),
                self.display_operand(rhs)
            ),
            Rvalue::Some(op) => format!("Some({})", self.display_operand(op)),
            Rvalue::Array { items, .. } => {
                let items: Vec<String> = items.iter().map(|op| self.display_operand(op)).collect();
                format!("[{}]", items.join(", "))
            }
            Rvalue::Repeat { ty, operand } => {
                let len = match self.types.get(*ty) {
                    Ty::Array { len, .. } => self.types.len(*len),
                    _ => 0,
                };
                format!("[{}; {len}]", self.display_operand(operand))
            }
            Rvalue::MakeSlice { start, len, .. } => format!(
                "Slice({}, {})",
                self.display_operand(start),
                self.display_operand(len)
            ),
            Rvalue::Cast { operand, ty } => {
                format!(
                    "{} as {}",
                    self.display_operand(operand),
                    self.display_ty(*ty)
                )
            }
            Rvalue::Struct {
                ty,
                variant,
                fields,
            } => {
                let Ty::Struct(def, args) = self.types.get(*ty) else {
                    return format!("struct literal of {}", self.display_ty(*ty));
                };
                let s = self.struct_def(*def, args);
                let (name, declared): (String, Vec<&(String, TypeId)>) = match variant {
                    Some(v) => {
                        let variants = s.variants.as_ref().expect("variants are of enums");
                        let name = format!("{}::{}", s.name, variants[*v].name);
                        (
                            name,
                            s.variant_fields(*v).iter().map(|&i| &s.fields[i]).collect(),
                        )
                    }
                    None => (s.name.clone(), s.fields.iter().collect()),
                };
                let fields: Vec<String> = declared
                    .into_iter()
                    .zip(fields)
                    .map(|((name, _), op)| format!("{name}: {}", self.display_operand(op)))
                    .collect();
                format!("{name} {{ {} }}", fields.join(", "))
            }
            Rvalue::Intrinsic {
                intrinsic, args, ..
            } => {
                let args: Vec<String> = args.iter().map(|a| self.display_operand(a)).collect();
                format!("{intrinsic:?}({})", args.join(", "))
            }
            Rvalue::Call { func, args } => {
                let args: Vec<String> = args.iter().map(|a| self.display_operand(a)).collect();
                format!("call {}({})", self.func(*func).name, args.join(", "))
            }
            Rvalue::CallIndirect { callee, args } => {
                let args: Vec<String> = args.iter().map(|a| self.display_operand(a)).collect();
                format!(
                    "call ({})({})",
                    self.display_operand(callee),
                    args.join(", ")
                )
            }
        }
    }

    fn display_operand(&self, op: &Operand) -> String {
        match op {
            Operand::Copy(place) => format!("copy {place}"),
            Operand::Move(place) => format!("move {place}"),
            Operand::Const(c) => match &c.kind {
                ConstKind::Int(n) => format!("const {n}_{}", self.display_ty(c.ty)),
                ConstKind::Float(x) => format!("const {x:?}_{}", self.display_ty(c.ty)),
                ConstKind::Bool(b) => format!("const {b}"),
                ConstKind::Str(s) => format!("const {s:?}"),
                ConstKind::Bytes(b) => format!("const {:?}", b.escape_ascii().to_string()),
                ConstKind::Unit => "const ()".into(),
                ConstKind::Func(f) => format!("const {}", self.func(*f).name),
                ConstKind::Zeroed => format!("const zeroed_{}", self.display_ty(c.ty)),
                ConstKind::Pending(f) => {
                    format!("const {} {}", Builtin::Const.name(), self.func(*f).name)
                }
                ConstKind::Aggregate(_) => format!("const {}", self.display_const(c)),
            },
        }
    }

    fn display_const(&self, c: &Const) -> String {
        match &c.kind {
            ConstKind::Aggregate(parts) => {
                let parts: Vec<String> = parts.iter().map(|p| self.display_const(p)).collect();
                match self.types.get(c.ty) {
                    Ty::Array { .. } => format!("[{}]", parts.join(", ")),
                    _ => format!("{{{}}}", parts.join(", ")),
                }
            }
            ConstKind::Int(n) => n.to_string(),
            ConstKind::Float(x) => format!("{x:?}"),
            ConstKind::Bool(b) => b.to_string(),
            ConstKind::Str(s) => format!("{s:?}"),
            ConstKind::Bytes(b) => format!("{:?}", b.escape_ascii().to_string()),
            ConstKind::Unit => "()".into(),
            ConstKind::Func(f) => self.func(*f).name.clone(),
            ConstKind::Zeroed => "zeroed".into(),
            ConstKind::Pending(f) => format!("{} {}", Builtin::Const.name(), self.func(*f).name),
        }
    }
}

impl Display for Mir {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::new();
        for (i, func) in self.funcs.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            self.write_func(&mut out, func)?;
        }
        f.write_str(&out)
    }
}

impl Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Derefs wrap everything before them: `(*_1).0`.
        let mut s = self.local.to_string();
        for projection in &self.projection {
            s = match projection {
                Projection::Field(i) => format!("{s}.{i}"),
                Projection::Deref => format!("(*{s})"),
                Projection::Index(index) => format!("{s}[{index}]"),
            };
        }
        f.write_str(&s)
    }
}
