use som_base::message::code;
use som_base::{Diagnostic, Fix, Label, msg};
use som_borrowcheck::BorrowError;
use som_resolve::ResolveError;
use som_typeck::TypeError;

use crate::{LibraryError, LibraryWarning, LoadError};

/// An error from any pass, keeping its pass-specific type.
#[derive(Debug)]
pub enum Error {
    Load(LoadError),
    Library(LibraryError),
    Resolve(ResolveError),
    Type(TypeError),
    Prove(som_prove::ProveError),
    Borrow(BorrowError),
    Comptime(som_comptime::ComptimeError),
    Unavailable(crate::targets::Unavailable),
    CantRun(crate::targets::CantRun),
    /// A shader that can't be compiled for the GPU.
    Shader(som_shader::ShaderError),
    /// An error in one instance of a function checked for each instance (`@if N >= 3`):
    /// `describe<2>`, first used at `used_at`.
    InInstance {
        instance: String,
        used_at: som_base::Span,
        inner: Box<Error>,
    },
}

impl Error {
    /// The name of the specific error, like `Mismatch` or `UseAfterMove`.
    pub fn kind(&self) -> String {
        let debug = match self {
            Error::Load(LoadError::Loop(e)) => return e.kind(),
            Error::Load(e) => format!("{e:?}"),
            Error::Library(e) => format!("{e:?}"),
            Error::Resolve(e) => format!("{e:?}"),
            Error::Type(e) => format!("{e:?}"),
            Error::Prove(e) => format!("{e:?}"),
            Error::Borrow(e) => format!("{e:?}"),
            Error::Comptime(e) => format!("{e:?}"),
            Error::Unavailable(e) => format!("{e:?}"),
            Error::CantRun(e) => format!("{e:?}"),
            Error::Shader(_) => return "Shader".into(),
            Error::InInstance { inner, .. } => return inner.kind(),
        };
        variant_name(&debug)
    }

    pub fn to_diagnostic(&self) -> Diagnostic {
        match self {
            Error::Load(e) => e.to_diagnostic(),
            Error::Library(e) => e.to_diagnostic(),
            Error::Resolve(e) => e.to_diagnostic(),
            Error::Type(e) => e.to_diagnostic(),
            Error::Prove(e) => e.to_diagnostic(),
            Error::Borrow(e) => e.to_diagnostic(),
            Error::Comptime(e) => e.to_diagnostic(),
            Error::Unavailable(e) => e.to_diagnostic(),
            Error::CantRun(e) => e.to_diagnostic(),
            Error::Shader(e) => e.to_diagnostic(),
            Error::InInstance {
                instance,
                used_at,
                inner,
            } => {
                let mut diagnostic = inner.to_diagnostic();
                diagnostic
                    .message
                    .0
                    .splice(0..0, msg!["in ", code(instance.clone()), ": "].0);
                diagnostic.with_label(Label::secondary(
                    used_at.clone(),
                    msg![code(instance.clone()), " is used here"],
                ))
            }
        }
    }
}

/// Something worth fixing that doesn't stop a program compiling.
#[derive(Debug)]
pub enum Warning {
    Library(LibraryWarning),
    /// `fib(20)`, which could be worked out while compiling: `@fib(20)`. A hint, not a
    /// warning: nothing's wrong with it.
    CouldBeConst(som_comptime::CouldBeConst),
    /// `@meta::warn("…")` or `@meta::hint("…")`, of the program or a package it uses.
    Reported(som_comptime::Said),
    /// What only stops it running on some other system than the one it's compiled for.
    Unavailable(crate::targets::Unavailable),
    CantRun(crate::targets::CantRun),
    /// ` as u16` of `let wide: u16 = byte as u16`: it would be converted without it. Shown
    /// faded in an editor, not said when compiling.
    NeedlessCast(som_base::Span),
    /// `string::from("a")` where a `string` is expected: `"a"` becomes one without it. The
    /// call, then its argument. Said when compiling too, and its call shown faded.
    NeedlessFrom {
        call: som_base::Span,
        arg: som_base::Span,
    },
    /// A condition that's always true, or never, from what's known where it's worked out:
    /// `if i < xs.len` where that's known already, `x >= 0` of a `u8`.
    SettledCondition(som_prove::conditions::Settled),
    /// What else the prover finds: an operation that always stops the program, a range with
    /// nothing in it, a `@require` that never holds (warnings); a `@require` that always
    /// holds, an `else` that never runs, a `get` that always has a value (hints).
    Proven(som_prove::findings::Found),
    /// `(a * b) + c`: parentheses, the whole group, that change nothing about how it reads.
    /// Likewise only shown faded.
    NeedlessParens(som_base::Span),
    /// `let n = 1;`: a `;` the line already ends the statement without. Likewise only shown
    /// faded.
    NeedlessSemicolon(som_base::Span),
    /// `x: i32,` with the next item on a line of its own, or the list's end next: a `,` that
    /// separates nothing the line doesn't already. Likewise only shown faded.
    NeedlessComma(som_base::Span),
    /// `Key::` of `Key::W`, where `W` alone names the same variant: the only enum in scope
    /// with one of that name, or the type matched decides. Likewise only shown faded.
    NeedlessQualifier(som_base::Span),
    /// `io::` of `io::File` after `use som::io`, or of `io::errno()` in module `io` itself, where the name
    /// alone names the same. Likewise only shown faded.
    NeedlessModule(som_base::Span),
    /// `Http` in `impl Http { fn new() -> Http … }`, or `List<T>` in `impl List`: the
    /// block's own type, which `Self` names. A hint; `som format` writes it too.
    CouldBeSelf(som_base::Span),
    /// `impl<T> List<T>`, which `impl List` says too. Only shown faded, unless it's a bound that goes
    /// in a `where`. `som format` writes it too.
    NeedlessImplParams(som_parser::ImplParams),
    /// Code that does nothing: a variable nothing reads, a needless `mut`, an unused `use` or
    /// private item, code never reached, a needless `else`, `== true`. Likewise only shown
    /// faded.
    Unused(crate::unused::Unused),
    /// Code that very likely doesn't do what it reads like: a loop that never goes round
    /// twice, an integer division converted to a float, a comparison with NaN, a `///`
    /// comment that documents nothing, `x * 0`.
    Suspicious(crate::suspicious::Suspicious),
    /// What could be said more simply: a `T!` that never fails, a `&mut` nothing changes
    /// through, `xs.where(p).first()`.
    Signature(crate::signatures::Hint),
    /// Code with a shorter form that means the same: `for … if c`, `return x if c`, `.x`,
    /// `x?`. Said with `--hints`.
    Shorter(crate::shorter::Shorter),
    /// What a `@draft` leaves to be checked as the program runs. A hint.
    Drafted(crate::drafted::Drafted),
}

impl Warning {
    /// The name of the specific warning, like `DeclaredInHeader`.
    pub fn kind(&self) -> String {
        let debug = match self {
            Warning::Library(w) => format!("{w:?}"),
            Warning::CouldBeConst(w) => format!("{w:?}"),
            Warning::Reported(_) => "Reported".to_string(),
            Warning::Unavailable(w) => format!("{w:?}"),
            Warning::CantRun(w) => format!("{w:?}"),
            Warning::NeedlessCast(_) => "NeedlessCast".to_string(),
            Warning::NeedlessFrom { .. } => "NeedlessFrom".to_string(),
            Warning::SettledCondition(_) => "SettledCondition".to_string(),
            Warning::Proven(found) => format!("{found:?}"),
            Warning::NeedlessParens(_) => "NeedlessParens".to_string(),
            Warning::NeedlessSemicolon(_) => "NeedlessSemicolon".to_string(),
            Warning::NeedlessComma(_) => "NeedlessComma".to_string(),
            Warning::NeedlessQualifier(_) => "NeedlessQualifier".to_string(),
            Warning::NeedlessModule(_) => "NeedlessModule".to_string(),
            Warning::CouldBeSelf(_) => "CouldBeSelf".to_string(),
            Warning::NeedlessImplParams(_) => "NeedlessImplParams".to_string(),
            Warning::Unused(u) => format!("{:?}", u.kind),
            Warning::Suspicious(s) => format!("{:?}", s.kind),
            Warning::Signature(h) => format!("{:?}", h.kind),
            Warning::Shorter(s) => format!("{:?}", s.kind),
            Warning::Drafted(_) => "Drafted".to_string(),
        };
        variant_name(&debug)
    }

    pub fn to_diagnostic(&self) -> Diagnostic {
        match self {
            Warning::Library(w) => w.to_diagnostic(),
            Warning::CouldBeConst(w) => could_be_const_diagnostic(w),
            Warning::Reported(said) => said.to_diagnostic(),
            Warning::Unavailable(w) => as_warning(w.to_diagnostic()),
            Warning::CantRun(w) => as_warning(w.to_diagnostic()),
            Warning::NeedlessCast(span) => Diagnostic::hint("this conversion isn't needed")
                .with_label(Label::primary(
                    span.clone(),
                    "it's converted without it, and every value it can be fits",
                ))
                .with_fix(Fix::replace(
                    msg!["remove ", code(span.get_text().trim().to_string())],
                    span.clone(),
                    String::new(),
                )),
            Warning::NeedlessFrom { call, arg } => {
                let (around, given) = (around(call, arg), arg.get_text().to_string());
                Diagnostic::hint(msg![code(call_name(call, arg)), " isn't needed"])
                    .with_label(Label::primary(
                        around[0].clone(),
                        "it's converted without it",
                    ))
                    .with_fix(Fix::replace(
                        msg!["write ", code(given.clone()), " alone"],
                        call.clone(),
                        given,
                    ))
            }
            Warning::SettledCondition(settled) => settled_diagnostic(settled),
            Warning::Proven(found) => found_diagnostic(found),
            Warning::NeedlessSemicolon(span) => Diagnostic::hint("this `;` isn't needed")
                .with_label(Label::primary(
                    span.clone(),
                    "the statement ends here without it",
                ))
                .with_fix(Fix::replace(
                    msg!["remove the `;`"],
                    span.clone(),
                    String::new(),
                )),
            Warning::NeedlessComma(span) => Diagnostic::hint("this `,` isn't needed")
                .with_label(Label::primary(span.clone(), "it reads the same without it"))
                .with_fix(Fix::replace(
                    msg!["remove the `,`"],
                    span.clone(),
                    String::new(),
                )),
            Warning::Unused(u) => u.to_diagnostic(),
            Warning::Suspicious(s) => s.to_diagnostic(),
            Warning::Signature(h) => h.to_diagnostic(),
            Warning::Shorter(s) => s.to_diagnostic(),
            Warning::Drafted(d) => d.to_diagnostic(),
            Warning::NeedlessImplParams(p) => {
                let (what, at) = match p.needless.first() {
                    Some(first) => (msg!["these parameters aren't needed"], first),
                    None => (msg!["an impl's bounds go in a ", code(som_lang::WHERE_KEYWORD)], &p.header),
                };
                let short = code(format!("impl{}", p.shorter));
                Diagnostic::hint(what)
                    .with_label(Label::primary(at.clone(), msg!["it's the same as ", short.clone()]))
                    .with_fix(Fix::replace(msg!["write ", short], p.header.clone(), p.shorter.clone()))
            }
            Warning::CouldBeSelf(span) => {
                let own = som_lang::SELF_TYPE;
                Diagnostic::hint(msg![code(span.get_text().to_string()), " can be written ", code(own)])
                    .with_label(Label::primary(span.clone(), "the type this impl block is for"))
                    .with_fix(Fix::replace(msg!["write ", code(own)], span.clone(), own.to_string()))
            }
            Warning::NeedlessQualifier(span) | Warning::NeedlessModule(span) => {
                let why = match self {
                    Warning::NeedlessModule(_) => "the name alone names it",
                    _ => "the variant's name alone names it",
                };
                let written = span.get_text().to_string();
                Diagnostic::hint(msg![code(written.clone()), " isn't needed"])
                    .with_label(Label::primary(span.clone(), why))
                    .with_fix(Fix::replace(
                        msg!["remove ", code(written)],
                        span.clone(),
                        String::new(),
                    ))
            }
            Warning::NeedlessParens(group) => {
                let (open, close) = parens_of(group);
                // `fail(why)` is `fail why`: a space where words would run together.
                let text = group.source.content();
                let left_out = |at: &som_base::Span| {
                    (som_parser::paren_replacement(text, at.start_offset).unwrap_or("")).to_string()
                };
                let edits = vec![
                    (open.clone(), left_out(&open)),
                    (close.clone(), left_out(&close)),
                ];
                Diagnostic::hint("these parentheses aren't needed")
                    .with_label(Label::primary(
                        open.clone(),
                        "it reads the same without them",
                    ))
                    .with_label(Label::secondary(close.clone(), ""))
                    .with_fix(Fix {
                        title: msg!["remove the parentheses"],
                        edits,
                    })
            }
        }
    }

    /// What an editor shows faded: the ` as T` of a cast, both parentheses, a `;` or `,`, or an
    /// enum's `Key::` or module's `io::`.
    pub fn faded(&self) -> Vec<som_base::Span> {
        match self {
            Warning::NeedlessCast(span)
            | Warning::NeedlessSemicolon(span)
            | Warning::NeedlessComma(span)
            | Warning::NeedlessQualifier(span)
            | Warning::NeedlessModule(span) => vec![span.clone()],
            Warning::NeedlessImplParams(p) => p.needless.clone(),
            Warning::Unused(u) => u.faded.clone(),
            Warning::NeedlessParens(group) => {
                let (open, close) = parens_of(group);
                vec![open, close]
            }
            Warning::NeedlessFrom { call, arg } => around(call, arg).to_vec(),
            _ => Vec::new(),
        }
    }

    /// Only an editor shows it, as code that does nothing.
    pub fn is_needless(&self) -> bool {
        matches!(
            self,
            Warning::NeedlessCast(_)
                | Warning::NeedlessParens(_)
                | Warning::NeedlessSemicolon(_)
                | Warning::NeedlessComma(_)
                | Warning::NeedlessQualifier(_)
                | Warning::NeedlessModule(_)
        ) || matches!(self, Warning::Unused(u) if !u.kind.is_likely_mistake())
            || matches!(self, Warning::NeedlessImplParams(p) if !p.needless.is_empty())
    }
}

/// The `(` and `)` of `group`.
fn parens_of(group: &som_base::Span) -> (som_base::Span, som_base::Span) {
    let start = group.start_offset;
    let end = start + group.length;
    let source = group.source.clone();
    (
        som_base::Span::from_range(start..start + 1, source.clone()),
        som_base::Span::from_range(end - 1..end, source),
    )
}

/// Said of a condition that's always true, or never: what it means for what it's part of.
fn settled_diagnostic(settled: &som_prove::conditions::Settled) -> Diagnostic {
    use som_prove::conditions::Kind;
    let label = match (settled.kind, settled.truth) {
        (Kind::Value, true) => "it's always true here",
        (Kind::Value, false) => "it's always false here",
        (_, true) => "what's known here says it always holds",
        (_, false) => "what's known here says it never holds",
    };
    // A condition that holds already says nothing: it's redundant, not something that's
    // true.
    if matches!((settled.kind, settled.truth), (Kind::If, true)) {
        let known = settled.span.get_text().to_string();
        let mut d = Diagnostic::hint("this condition isn't needed")
            .with_label(Label::primary(settled.span.clone(), "it holds here already"))
            .with_reason(msg![
                code(known),
                " is known before it: what it guards always runs"
            ]);
        if let Some(fix) = &settled.fix {
            d = d.with_fix(fix.clone());
        }
        return d;
    }
    let (message, hint) = match (settled.kind, settled.truth) {
        (Kind::If, true) => unreachable!("said above"),
        (Kind::If, false) => ("this condition is never true", "what it guards never runs"),
        (Kind::ElseIf, true) => (
            "this `else if` is always true",
            "the branches before it leave only this case: it can be a plain `else`",
        ),
        (Kind::ElseIf, false) => (
            "this `else if` is never true",
            "the branches before it cover every case: it never runs",
        ),
        (Kind::While, true) => (
            "this loop's condition is always true",
            "it only ends at a `break` or `return`: it can be a `loop`",
        ),
        (Kind::While, false) => ("this loop's condition is never true", "the loop never runs"),
        (Kind::Side, true) => (
            "this side of the `&&` is always true",
            "the other side alone says the same",
        ),
        (Kind::Side, false) => (
            "this side of the `||` is never true",
            "the other side alone says the same",
        ),
        (Kind::Value, true) => ("this is always true", "it's the same as `true`"),
        (Kind::Value, false) => ("this is always false", "it's the same as `false`"),
    };
    // What it guards never running is likely a mistake; one that's only redundant isn't.
    let redundant = matches!(
        (settled.kind, settled.truth),
        (Kind::ElseIf | Kind::While, true) | (Kind::Side, _)
    );
    let mut d = match redundant {
        true => Diagnostic::hint(message),
        false => Diagnostic::warning(message),
    }
    .with_label(Label::primary(settled.span.clone(), label))
    .with_reason(hint);
    if let Some(fix) = &settled.fix {
        d = d.with_fix(fix.clone());
    }
    d
}

/// What `call` has around `arg`: `string::from(` and `)`.
fn around(call: &som_base::Span, arg: &som_base::Span) -> [som_base::Span; 2] {
    let (start, end) = (call.start_offset, call.start_offset + call.length);
    let (inner, after) = (arg.start_offset, arg.start_offset + arg.length);
    [
        som_base::Span::from_range(start..inner, call.source.clone()),
        som_base::Span::from_range(after..end, call.source.clone()),
    ]
}

/// `string::from` of `string::from("a")`.
fn call_name(call: &som_base::Span, arg: &som_base::Span) -> String {
    let before = &around(call, arg)[0];
    before
        .get_text()
        .trim_end()
        .trim_end_matches('(')
        .trim_end()
        .to_string()
}

fn as_warning(mut diagnostic: Diagnostic) -> Diagnostic {
    diagnostic.severity = som_base::diagnostics::Severity::Warning;
    diagnostic
}

/// `UseAfterMove` of `UseAfterMove { … }`.
fn variant_name(debug: &str) -> String {
    debug
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Said like a moved value is: where it is, where what it's given comes from, why, then
/// what to do about it.
fn could_be_const_diagnostic(w: &som_comptime::CouldBeConst) -> Diagnostic {
    let result = match &w.value {
        Some(value) => msg![code(value.clone())],
        None => msg!["the same value"],
    };
    let mut d = Diagnostic::hint(msg![
        code(w.call.clone()),
        " can be written ",
        code(w.fix.clone())
    ])
    .with_label(Label::primary(
        w.span.clone(),
        msg!["it's always ", result.clone()],
    ));
    for (name, value, set_at) in &w.known {
        d = d.with_label(Label::secondary(
            set_at.clone(),
            msg![code(name.clone()), " is always ", code(value.clone())],
        ));
    }
    d.with_reason(msg![
        code(w.call.clone()),
        " is a pure function and its arguments never change, so its value doesn't either: ",
        result.clone()
    ])
    .with_reason(msg![
        code(w.fix.clone()),
        " works it out while compiling, and uses ",
        result,
        " instead"
    ])
    .with_advice("if this should run each time (it's quick, or it's being timed), leave it as it is")
    .with_fix(Fix::replace(
        msg!["work it out while compiling: ", code(w.fix.clone())],
        w.span.clone(),
        w.fix.clone(),
    ))
}

/// Said of what the prover finds besides what's wrong: what it means for the program.
fn found_diagnostic(found: &som_prove::findings::Found) -> Diagnostic {
    use som_prove::findings::{Attribute, Found};
    let attribute = |of: &Attribute| match of {
        Attribute::Require { .. } => "@require",
        Attribute::Contract { .. } | Attribute::StructContract { .. } => "@contract",
    };
    match found {
        Found::AlwaysStops {
            span,
            op,
            ty,
            range,
        } => {
            let label = match range {
                Some((least, most)) if least == most => {
                    msg!["what's known here says it's ", code(least.to_string())]
                }
                Some((least, most)) => msg![
                    "what's known here says it's from ",
                    code(least.to_string()),
                    " to ",
                    code(most.to_string())
                ],
                None => msg!["what's known here says the left side is always below the right"],
            };
            Diagnostic::warning(msg![
                "this ",
                code(op.clone()),
                " always goes past what ",
                code(ty.clone()),
                " holds"
            ])
            .with_label(Label::primary(span.clone(), label))
            .with_reason("wherever it's worked out, the program stops there")
        }
        Found::ShiftedOut { span, op, ty, bits } => {
            let gives = match op.as_str() {
                ">>" if !ty.starts_with('u') => msg![
                    "it's always ",
                    code("0"),
                    ", or ",
                    code("-1"),
                    " of a value below 0"
                ],
                _ => msg!["it's always ", code("0")],
            };
            Diagnostic::warning(msg!["this ", code(op.clone()), " moves every bit out"])
                .with_label(Label::primary(
                    span.clone(),
                    msg![
                        "it's always by at least ",
                        bits.to_string(),
                        ", the bits ",
                        code(ty.clone()),
                        " has"
                    ],
                ))
                .with_reason(gives)
        }
        Found::LossyCast {
            span,
            from,
            to,
            range: (least, most),
        } => {
            let is = match least == most {
                true => msg!["it's always ", code(least.to_string())],
                false => msg![
                    "it's always from ",
                    code(least.to_string()),
                    " to ",
                    code(most.to_string())
                ],
            };
            Diagnostic::warning(msg!["this conversion to ", code(to.clone()), " always loses bits"])
                .with_label(Label::primary(span.clone(), is))
                .with_reason(msg![
                    code(from.clone()),
                    " is never a value ",
                    code(to.clone()),
                    " holds: only its low bits are kept"
                ])
        }
        Found::EmptyRange { span, start, end } => Diagnostic::warning("this range is always empty")
            .with_label(Label::primary(
                span.clone(),
                msg![
                    "what's known here says ",
                    code(start.clone()),
                    " is never below ",
                    code(end.clone())
                ],
            ))
            .with_reason("the loop never runs: a range counts up, from its start to its end"),
        Found::NeverHolds { span, of } => {
            let hint = match of {
                Attribute::Require { func } => msg![code(func.clone()), " can never be called"],
                Attribute::Contract { func } => msg![code(func.clone()), " can never return a value"],
                Attribute::StructContract { strukt } => {
                    msg!["no ", code(strukt.clone()), " can ever be made"]
                }
            };
            Diagnostic::warning(msg!["this ", code(attribute(of)), " never holds"])
                .with_label(Label::primary(
                    span.clone(),
                    "the types, and what's said before it, say it never does",
                ))
                .with_reason(hint)
        }
        Found::AlwaysHolds { span, of, fix } => {
            let hint = match of {
                Attribute::Require { func } => msg![
                    "it says nothing: every call of ",
                    code(func.clone()),
                    " keeps it"
                ],
                Attribute::Contract { func } => {
                    msg![
                        "it says nothing of what ",
                        code(func.clone()),
                        " returns that isn't known already"
                    ]
                }
                Attribute::StructContract { strukt } => {
                    msg![
                        "it says nothing of a ",
                        code(strukt.clone()),
                        " that isn't known already"
                    ]
                }
            };
            let d = Diagnostic::hint(msg!["this ", code(attribute(of)), " always holds"])
                .with_label(Label::primary(
                    span.clone(),
                    "the types, and what's said before it, say it always does",
                ))
                .with_reason(hint);
            match fix {
                Some(fix) => d.with_fix(fix.clone()),
                None => d,
            }
        }
        Found::NeedlessElse {
            span,
            value,
            never_fails,
            fix,
        } => {
            let (label, hint) = match never_fails {
                Some(func) => (
                    msg![code(func.clone()), " never fails"],
                    msg![
                        code(func.clone()),
                        " returns a ",
                        code("T!"),
                        " but nothing in it fails: it could return the value itself"
                    ],
                ),
                None => (
                    msg![code(value.clone()), " always holds a value here"],
                    msg![code(value.clone()), " alone is the value it holds"],
                ),
            };
            let d = Diagnostic::hint("this `else` never runs")
                .with_label(Label::primary(span.clone(), label))
                .with_reason(hint);
            match fix {
                Some(fix) => d.with_fix(fix.clone()),
                None => d,
            }
        }
        Found::NeedlessBound { span, call, fix } => {
            Diagnostic::hint(msg![code(call.clone()), " isn't needed here"])
                .with_label(Label::primary(
                    span.clone(),
                    "what's known here says it returns the value it's called on",
                ))
                .with_fix(fix.clone())
        }
        Found::NeedlessWrap {
            span,
            op,
            plain,
            saturates,
            fix,
        } => Diagnostic::hint(msg![code(op.clone()), " isn't needed here"])
            .with_label(Label::primary(
                span.clone(),
                match saturates {
                    true => "it never goes past an end of its type, so there's nothing to keep it at",
                    false => "it never goes past an end of its type, so there's nothing to wrap",
                },
            ))
            .with_reason(msg![code(plain.clone()), " stops the program if that ever changes"])
            .with_fix(fix.clone()),
        Found::NeedlessTry { span, func } => {
            Diagnostic::hint(msg!["this ", code("?"), " isn't needed"])
                .with_label(Label::primary(
                    span.clone(),
                    msg![code(func.clone()), " never fails"],
                ))
                .with_reason(msg![
                    code(func.clone()),
                    " returns a ",
                    code("T!"),
                    " but nothing in it fails: it could return the value itself"
                ])
        }
        Found::NeverEnds { span, condition } => {
            let why = match condition {
                Some(c) => msg![
                    "it holds as the loop is entered and nothing in the loop changes ",
                    code(c.clone()),
                    " or leaves it"
                ],
                None => msg!["nothing in the loop leaves it or runs anything that could"],
            };
            Diagnostic::warning("this loop never ends").with_label(Label::primary(span.clone(), why))
        }
        Found::NeverTaken { span, pattern, fix } => {
            let d = Diagnostic::hint(msg!["the arm ", code(pattern.clone()), " is never taken"])
                .with_label(Label::primary(
                    span.clone(),
                    "what's known of the value here says it's never this",
                ));
            match fix {
                Some(fix) => d.with_fix(fix.clone()),
                None => d,
            }
        }
        Found::NeedlessClamp { span, call, fix } => {
            Diagnostic::hint(msg![code(call.clone()), " isn't needed here"])
                .with_label(Label::primary(
                    span.clone(),
                    "what's known here says the index is always inside",
                ))
                .with_reason("`get` reads the item without clamping the index")
                .with_fix(fix.clone())
        }
        Found::GetInRange { span, get, fix } => {
            Diagnostic::hint(msg![code(get.clone()), " always has a value here"])
                .with_label(Label::primary(
                    span.clone(),
                    "what's known here says the index is always inside",
                ))
                .with_reason("indexing says the same, without the `else`")
                .with_fix(fix.clone())
        }
    }
}
