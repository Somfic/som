use som_base::message::code;
use som_base::{Diagnostic, Label, Span, msg};

#[derive(Debug, Clone)]
pub enum BorrowError {
    UseAfterMove {
        name: String,
        ty: String,
        span: Span,
        moved_at: Span,
    },
    MoveOutOfReference {
        name: String,
        span: Span,
    },
    MoveWhileBorrowed {
        name: String,
        span: Span,
        borrowed_at: Span,
        /// Where what holds the borrow is next used, which keeps it going.
        later: Option<Span>,
    },
    ConflictingBorrow {
        name: String,
        span: Span,
        mutable: bool,
        existing_at: Span,
        existing_mutable: bool,
        /// The existing borrow is a closure's capture, lent for as long as the closure is.
        existing_captured: bool,
        /// Where what holds the existing borrow is next used, which keeps it going.
        later: Option<Span>,
    },
    UseWhileMutBorrowed {
        name: String,
        span: Span,
        borrowed_at: Span,
        /// Where what holds the borrow is next used, which keeps it going.
        later: Option<Span>,
    },
    AssignWhileBorrowed {
        name: String,
        span: Span,
        borrowed_at: Span,
        /// Where what holds the borrow is next used, which keeps it going.
        later: Option<Span>,
    },
    DanglingReference {
        /// `None` for a temporary.
        name: Option<String>,
        borrowed_at: Span,
        dies_at: Span,
    },
    OutNotAssigned {
        name: String,
        span: Span,
    },
    OutReadBeforeAssigned {
        name: String,
        span: Span,
    },
    /// Dropped at the end of its statement: `let r = make().get();`.
    TemporaryDropped {
        borrowed_at: Span,
        dropped_at: Span,
        /// It's given back by the function it ends with.
        returned: bool,
    },
    MoveOutOfDrop {
        name: String,
        ty: String,
        span: Span,
    },
    /// A reference a coroutine has from before a `yield`, read after it.
    HeldOverYield {
        /// `None` for a temporary.
        name: Option<String>,
        made_at: Span,
        yields_at: Span,
        used_at: Option<Span>,
    },
    /// A coroutine that holds another of itself over a `yield`.
    CoroutineInItself {
        span: Span,
    },
    EndlessRecursion {
        name: String,
        span: Span,
    },
}

fn kind(mutable: bool) -> &'static str {
    if mutable { "mutable" } else { "immutable" }
}

impl BorrowError {
    pub fn to_diagnostic(&self) -> Diagnostic {
        match self {
            BorrowError::UseAfterMove {
                name,
                ty,
                span,
                moved_at,
            } => {
                let d = Diagnostic::error(msg![code(name), " is used after it's consumed"]);
                // The same code moving it twice: a loop, which moved it the time before, or
                // one expression using it twice, `[a, a]`.
                let d = if moved_at.start_offset == span.start_offset {
                    d.with_label(Label::primary(
                        span.clone(),
                        msg![
                            "consumed here more than once: by a loop going round again, ",
                            "or by using it twice here"
                        ],
                    ))
                } else {
                    d.with_label(Label::primary(
                        span.clone(),
                        "tried to use here, but it's gone",
                    ))
                    .with_label(Label::secondary(
                        moved_at.clone(),
                        "consumed here, gone after this point",
                    ))
                };
                d.with_reason(msg![
                    code(name),
                    " is a ",
                    code(ty),
                    ", which moves rather than copies: once it's consumed, it's gone"
                ])
                .with_advice(
                    "consume it only after its other uses, or only in the branch that needs it",
                )
                .with_advice(msg![
                    "or, if a reference is enough where it's consumed, borrow it there: ",
                    code(format!("&{name}"))
                ])
            }
            BorrowError::MoveOutOfReference { name, span } => {
                // What `*r` is moved out of is already behind the reference `r`.
                let borrowed = match name.strip_prefix('*') {
                    Some(reference) => reference.to_string(),
                    None => format!("&{name}"),
                };
                Diagnostic::error(msg!["can't move ", code(name), " out of a reference"])
                    .with_label(Label::primary(span.clone(), "moved here"))
                    .with_advice(msg!["borrow it instead, with ", code(borrowed)])
            }
            BorrowError::MoveWhileBorrowed {
                name,
                span,
                borrowed_at,
                later,
            } => later_used(
                Diagnostic::error(msg!["can't move ", code(name), " because it's borrowed"])
                    .with_label(Label::primary(span.clone(), "moved here"))
                    .with_label(Label::secondary(borrowed_at.clone(), "borrowed here")),
                later,
                span,
                "borrow",
            ),
            BorrowError::ConflictingBorrow {
                name,
                span,
                mutable,
                existing_at,
                existing_mutable,
                existing_captured,
                later,
            } => {
                let d = Diagnostic::error(msg![
                    "can't borrow ",
                    code(name),
                    format!(
                        " as {} because it's also borrowed as {}",
                        kind(*mutable),
                        kind(*existing_mutable)
                    ),
                ])
                .with_label(Label::primary(
                    span.clone(),
                    format!("{} borrow here", kind(*mutable)),
                ));
                let d = later_used(d, later, span, &format!("{} borrow", kind(*existing_mutable)));
                let argument = later.as_ref().is_some_and(|l| l != span && encloses(l, span));
                let d = match argument {
                    true => d.with_advice(msg![
                        "give the argument a variable of its own first, so it's worked out before the call borrows ",
                        code(name)
                    ]),
                    false => d,
                };
                match existing_captured {
                    false => d.with_label(Label::secondary(
                        existing_at.clone(),
                        format!("first {} borrow here", kind(*existing_mutable)),
                    )),
                    true => d
                        .with_label(Label::secondary(
                            existing_at.clone(),
                            msg!["this closure captures ", code(name), ", lent while the closure is held"],
                        ))
                        .with_reason(msg![
                            "a closure can't read what the call it's given to changes"
                        ])
                        .with_advice(msg![
                            "have that call give the closure what it reads of ",
                            code(name),
                            ", or change it in a call of its own"
                        ]),
                }
            }
            BorrowError::UseWhileMutBorrowed {
                name,
                span,
                borrowed_at,
                later,
            } => later_used(
                Diagnostic::error(msg!["can't use ", code(name), " because it's mutably borrowed"])
                    .with_label(Label::primary(span.clone(), "used here"))
                    .with_label(Label::secondary(borrowed_at.clone(), "mutable borrow here")),
                later,
                span,
                "mutable borrow",
            ),
            BorrowError::AssignWhileBorrowed {
                name,
                span,
                borrowed_at,
                later,
            } => later_used(
                Diagnostic::error(msg!["can't assign to ", code(name), " because it's borrowed"])
                    .with_label(Label::primary(span.clone(), "assigned here"))
                    .with_label(Label::secondary(borrowed_at.clone(), "borrowed here")),
                later,
                span,
                "borrow",
            ),
            BorrowError::DanglingReference {
                name: None,
                borrowed_at,
                dies_at,
            } => {
                // No name to give it: a value made for the expression, like a collection
                // literal's elements behind a slice.
                Diagnostic::error("reference to a temporary value outlives it")
                    .with_label(Label::primary(
                        borrowed_at.clone(),
                        "this value is temporary",
                    ))
                    .with_label(Label::secondary(
                        dies_at.last_char(),
                        "it stops existing at the end of this block",
                    ))
            }
            BorrowError::DanglingReference {
                name: Some(name),
                borrowed_at,
                dies_at,
            } => Diagnostic::error(msg!["reference to ", code(name), " outlives it"])
                .with_label(Label::primary(borrowed_at.clone(), "borrowed here"))
                .with_label(Label::secondary(
                    dies_at.last_char(),
                    msg![code(name), " stops existing here"],
                )),
            BorrowError::OutNotAssigned { name, span } => Diagnostic::error(msg![
                code("out"),
                " parameter ",
                code(name),
                " isn't assigned on every path"
            ])
            .with_label(Label::primary(
                span.clone(),
                "the function can return without assigning this",
            )),
            BorrowError::OutReadBeforeAssigned { name, span } => Diagnostic::error(msg![
                code("out"),
                " parameter ",
                code(name),
                " is read before it's assigned"
            ])
            .with_label(Label::primary(span.clone(), "read here"))
            .with_reason("callers pass a fresh variable, so it has no value until it's assigned"),
            BorrowError::TemporaryDropped { borrowed_at, returned: true, .. } => {
                Diagnostic::error("can't return a reference to a temporary value")
                    .with_label(Label::primary(borrowed_at.clone(), "this value ends with the function"))
                    .with_advice("return the value itself, not a reference to it")
            }
            BorrowError::TemporaryDropped {
                borrowed_at,
                dropped_at,
                returned: false,
            } => Diagnostic::error("temporary value dropped while still borrowed")
                .with_label(Label::primary(
                    borrowed_at.clone(),
                    "this value is temporary",
                ))
                .with_label(Label::secondary(
                    dropped_at.last_char(),
                    "it's dropped at the end of this statement",
                ))
                .with_advice("give it a variable of its own first, so it lives until that ends"),
            BorrowError::HeldOverYield { name, made_at, yields_at, used_at } => {
                let title = match name {
                    Some(name) => msg![code(name), " can't be held over a ", code(som_lang::YIELD_KEYWORD)],
                    None => msg!["a reference can't be held over a ", code(som_lang::YIELD_KEYWORD)],
                };
                let mut d = Diagnostic::error(title)
                    .with_label(Label::primary(yields_at.clone(), "it stops here, and what's lent may be gone once it goes on"))
                    .with_label(Label::secondary(made_at.clone(), "has a reference"));
                if let Some(used_at) = used_at {
                    d = d.with_label(Label::secondary(used_at.clone(), "used here, after it"));
                }
                d.with_advice(msg!["borrow it again after the ", code(som_lang::YIELD_KEYWORD), ", or keep the value itself"])
            }
            BorrowError::CoroutineInItself { span } => {
                Diagnostic::error("this coroutine holds another of itself, so it would be endlessly large")
                    .with_label(Label::primary(span.clone(), "holds one of its own over a `yield`"))
                    .with_advice(msg!["put the one inside behind a pointer: ", code("Rc::new(…)")])
            }
            BorrowError::MoveOutOfDrop { name, ty, span } => {
                Diagnostic::error(msg!["can't move out of ", code(name)])
                    .with_label(Label::primary(
                        span.clone(),
                        msg![
                            code(ty.clone()),
                            " implements ",
                            code("Drop"),
                            ", which needs it"
                        ],
                    ))
                    .with_advice(msg!["borrow it instead: ", code(format!("&{name}"))])
            }
            BorrowError::EndlessRecursion { name: _, span } => {
                Diagnostic::error(msg!["infinite recursion"])
                    .with_label(Label::primary(
                        span.clone(),
                        "every path gets here before it can return",
                    ))
                    .with_reason("it never returns")
                    .with_advice("give it a way to finish without this call")
            }
        }
    }
}

/// Whether `outer` holds all of `inner`.
fn encloses(outer: &Span, inner: &Span) -> bool {
    outer.start_offset <= inner.start_offset
        && inner.start_offset + inner.length <= outer.start_offset + outer.length
}

/// A label at `later`, where the borrow is next used: what keeps it going past `span`, where
/// it conflicts. A borrow lasts up to its last use, so that's what to move or end.
fn later_used(d: Diagnostic, later: &Option<Span>, span: &Span, borrow: &str) -> Diagnostic {
    let contains = |later: &Span| encloses(later, span);
    match later {
        // Around it, `for x in &xs { … }`: what it goes through, for the next value.
        Some(later) if later != span && contains(later) && later.get_text().starts_with("for ") => d
            .with_label(Label::secondary(
                later.clone(),
                format!("{borrow} used here, by the loop for its next value"),
            )),
        // Around it: the call it's an argument of, `b.put(b.take())`, made once its arguments are.
        Some(later) if later != span && contains(later) => d.with_label(Label::secondary(
            later.clone(),
            format!("{borrow} used here, by the call this is an argument of"),
        )),
        // Before it in the text: reached again by going round a loop.
        Some(later) if later.start_offset < span.start_offset => d.with_label(Label::secondary(
            later.clone(),
            format!("{borrow} used here, the next time round the loop"),
        )),
        Some(later) if later != span => {
            d.with_label(Label::secondary(later.clone(), format!("{borrow} later used here")))
        }
        _ => d,
    }
}
