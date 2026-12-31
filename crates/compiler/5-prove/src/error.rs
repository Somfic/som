use som_base::message::code;
use som_base::{Diagnostic, Fix, Label, Message, Span, msg};

#[derive(Debug, Clone)]
pub enum ProveError {
    /// `xs[i]` where `i` isn't known to be below `xs.len`.
    MaybeOutOfBounds {
        /// It's known to be outside, rather than not known to be inside.
        never: bool,
        /// The index and what it has to be below, as written: `i`, `xs.len`.
        index: String,
        len: String,
        /// The index is a number written out, `xs[2]`.
        written: bool,
        /// The index can be negative, so it has to be known not to be.
        signed: bool,
        /// `t.len - 1`: below the length where it doesn't go below 0, which isn't known.
        wraps: bool,
        /// What is known: `xs.len` is only known to be at least 3.
        known: Message,
        span: Span,
        /// Using `xs.get(i)` instead, where it's read.
        get_fix: Option<Fix>,
        /// The check that would do: `i < xs.len`.
        check: String,
        fix: Option<Fix>,
    },
    /// A call of a function whose `@require` isn't known to hold there.
    Unproven {
        /// The function, and its condition as it reads at the call: `k < xs.len`.
        func: String,
        condition: String,
        /// What it means, if its `@require` says.
        reason: Option<String>,
        /// It's known not to hold, rather than not known to.
        never: bool,
        span: Span,
        /// The `@require` it's from.
        declared: Span,
        fix: Option<Fix>,
    },
    /// `a / b` or `a % b` of integers where `b` isn't known not to be 0.
    MaybeZeroDivisor {
        /// The divisor is a `0` written out.
        written: bool,
        /// The divisor as written, and the check that would do: `n - 5`, `(n - 5) != 0`.
        divisor: String,
        check: String,
        /// It's known to be 0, rather than not known not to be.
        never: bool,
        span: Span,
        fix: Option<Fix>,
    },
    /// An integer used as a narrower integer type, `let b: u8 = n`, that isn't known to fit.
    MaybeDoesNotFit {
        /// It as written, and the type it's used as.
        value: String,
        ty: String,
        /// The least and most it's known to be.
        least: i128,
        most: i128,
        /// No value it can be fits, rather than not every one known to.
        never: bool,
        span: Span,
        fix: Fix,
    },
    /// `@contract .len <= .mem.capacity` not known to hold where a method changing one ends, or
    /// of one being `made`.
    InvariantBroken {
        condition: String,
        never: bool,
        made: bool,
        /// After a field's written from outside the struct's methods: the struct, if so.
        written: Option<String>,
        span: Span,
        declared: Span,
    },
    /// `@contract result < .capacity` not known to hold of what's given back here.
    EnsuresUnmet {
        condition: String,
        reason: Option<String>,
        never: bool,
        span: Span,
        declared: Span,
    },
    /// `kernel(x)` in a function with `@contract kernel(i) => i < items.len`, where it isn't
    /// known to hold of `x`.
    CalledWithUnmet {
        /// The parameter called, and the fact as it reads there: `x < items.len`.
        callee: String,
        condition: String,
        reason: Option<String>,
        never: bool,
        span: Span,
        /// The `@contract` it's from.
        declared: Span,
        fix: Option<Fix>,
    },
    /// In a `@draft` a shader runs: the GPU can't stop, so what's checked when the program runs
    /// elsewhere has to be proven here.
    UncheckedOnGpu { needs: String, span: Span },
    /// A `@require` the prover can't follow: one that calls a function, say.
    UnfollowedWhere { span: Span },
    /// A `@require` on a trait's method in an implementation: code calling it through the
    /// trait only knows the trait's.
    WhereOnImpl {
        method: String,
        trait_: String,
        span: Span,
    },
}

impl ProveError {
    pub fn span(&self) -> &Span {
        match self {
            ProveError::MaybeOutOfBounds { span, .. }
            | ProveError::Unproven { span, .. }
            | ProveError::CalledWithUnmet { span, .. }
            | ProveError::InvariantBroken { span, .. }
            | ProveError::EnsuresUnmet { span, .. }
            | ProveError::MaybeZeroDivisor { span, .. }
            | ProveError::MaybeDoesNotFit { span, .. }
            | ProveError::UncheckedOnGpu { span, .. }
            | ProveError::UnfollowedWhere { span }
            | ProveError::WhereOnImpl { span, .. } => span,
        }
    }

    pub fn to_diagnostic(&self) -> Diagnostic {
        match self {
            ProveError::UncheckedOnGpu { needs, span } => Diagnostic::error(msg![
                "a shader runs this, and can't check it as ",
                code("@draft"),
                " would"
            ])
            .with_label(Label::primary(span.clone(), format!("it has to be known that {needs}")))
            .with_reason("the GPU can't stop a program")
            .with_advice("in what a shader runs, check it with an `if`, or prove it as without `@draft`"),
            ProveError::MaybeOutOfBounds {
                never,
                index,
                len,
                written,
                signed,
                wraps,
                known,
                span,
                get_fix,
                check,
                fix,
            } => {
                let d = Diagnostic::error(msg![
                    "index ",
                    code(index.clone()),
                    match never {
                        true => " is out of bounds",
                        false => " is possibly out of bounds",
                    }
                ])
                .with_label(Label::primary(span.clone(), known.clone()));
                // `t[t.len]`: no check makes it inside, and `get` always gives `none`.
                if *never {
                    return d.with_reason(match written {
                        true => msg![code(len.clone()), " is never more than ", code(index.clone()), " here"],
                        false => msg![code(index.clone()), " is never below ", code(len.clone()), " here"],
                    });
                }
                let d = d.with_reason(match written {
                    _ if *wraps => msg![
                        "can't tell ",
                        code(index.clone()),
                        " doesn't go below 0 here: where it doesn't, it's below ",
                        code(len.clone())
                    ],
                    true => msg![
                        "can't tell ",
                        code(len.clone()),
                        " is more than ",
                        code(index.clone()),
                        " here"
                    ],
                    false if *signed => msg![
                        "can't tell ",
                        code(index.clone()),
                        " is at least 0 and below ",
                        code(len.clone()),
                        " here"
                    ],
                    false => msg![
                        "can't tell ",
                        code(index.clone()),
                        " is below ",
                        code(len.clone()),
                        " here"
                    ],
                });
                // Where the check can't be put in for you: what to write.
                let d = match fix {
                    Some(fix) => d.with_fix(fix.clone()),
                    None => d.with_advice(match written {
                        true => msg![
                            "check the length first: ",
                            code(format!("if {check} {{ … }}"))
                        ],
                        false => msg!["check it first: ", code(format!("if {check} {{ … }}"))],
                    }),
                };
                // Only a variable can be the one a loop goes over.
                let plain = index.chars().all(|c| c.is_alphanumeric() || c == '_');
                let d = match *written || !plain {
                    true => d,
                    false => d.with_advice(msg![
                        "or loop over the positions: ",
                        code(format!("for {index} in 0..{len}"))
                    ]),
                };
                match get_fix {
                    Some(fix) => d.with_fix(fix.clone()),
                    None => d,
                }
            }
            ProveError::MaybeZeroDivisor {
                written: true,
                span,
                ..
            } => Diagnostic::error("dividing by zero")
                .with_label(Label::primary(span.clone(), "this is 0"))
                .with_reason("dividing by zero has no answer"),
            ProveError::MaybeZeroDivisor {
                written: false,
                divisor,
                check,
                never,
                span,
                fix,
            } => {
                let d = Diagnostic::error(match never {
                    true => msg!["dividing by zero: ", code(divisor.clone()), " is 0 here"],
                    false => msg!["dividing by ", code(divisor.clone()), ", which might be 0"],
                })
                .with_label(Label::primary(
                    span.clone(),
                    match never {
                        true => msg!["this is 0"],
                        false => msg!["can't tell it isn't 0"],
                    },
                ))
                .with_reason(msg![
                    "dividing by zero has no answer, and nothing is checked when the program \
                     runs, so ",
                    code(divisor.clone()),
                    " has to be known not to be 0 here"
                ]);
                match fix {
                    Some(fix) => d.with_fix(fix.clone()),
                    None => d.with_advice(msg![
                        "check it first: ",
                        code(format!("if {check} {{ … }}"))
                    ]),
                }
            }
            ProveError::MaybeDoesNotFit {
                value,
                ty,
                least,
                most,
                never,
                span,
                fix,
            } => Diagnostic::error(match never {
                true => msg![code(value.clone()), " doesn't fit in ", code(ty.clone())],
                false => msg![code(value.clone()), " might not fit in a ", code(ty.clone())],
            })
            .with_label(Label::primary(
                span.clone(),
                match least == most {
                    true => msg!["this is ", least.to_string()],
                    false => msg!["this is from ", least.to_string(), " to ", most.to_string()],
                },
            ))
            .with_reason(msg![
                "it's used as ",
                code(ty.clone()),
                " here, and nothing is checked when the program runs, so every value it can be \
                 has to fit"
            ])
            .with_fix(fix.clone()),
            ProveError::EnsuresUnmet {
                condition,
                reason,
                never,
                span,
                declared,
            } => {
                let holds = match never {
                    true => " is false of what's given here",
                    false => " holds of what's given here",
                };
                let what = match reason {
                    Some(reason) => msg!["it's said to: ", reason.clone()],
                    None => msg!["what it says of what it returns"],
                };
                let unproven = if *never { "" } else { "can't tell " };
                Diagnostic::error(msg![unproven, code(condition.clone()), holds])
                    .with_label(Label::primary(span.clone(), "given here"))
                    .with_label(Label::secondary(declared.clone(), what))
            }
            ProveError::InvariantBroken {
                condition,
                never,
                made,
                written,
                span,
                declared,
            } => {
                let holds = match never {
                    true => " is false",
                    false => " holds",
                };
                let place = match (made, written) {
                    (true, _) => " of what's made here",
                    (false, Some(_)) => " after this is written",
                    (false, None) => " where this ends",
                };
                let unproven = if *never { "" } else { "can't tell " };
                let d = Diagnostic::error(msg![unproven, code(condition.clone()), holds, place])
                    .with_label(Label::primary(span.clone(), "it has to hold here"))
                    .with_label(Label::secondary(declared.clone(), "what's always so of it"));
                match written {
                    Some(owner) => d.with_reason(msg![
                        "outside ",
                        code(owner.clone()),
                        "'s methods it holds after every write; a method can change several fields and have it hold again where it ends"
                    ]),
                    None => d,
                }
            }
            ProveError::WhereOnImpl {
                method,
                trait_,
                span,
            } => Diagnostic::error(msg![
                code(method.clone()),
                " can't add a ",
                code("@require"),
                " to the one ",
                code(trait_.clone()),
                " gives it"
            ])
            .with_label(Label::primary(span.clone(), "added here"))
            .with_reason(msg![
                "code calling it through ",
                code(trait_.clone()),
                " only knows the trait's conditions, so it can't make sure of this one"
            ])
            .with_advice(msg![
                "check it inside ",
                code(method.clone()),
                " instead, or put it on ",
                code(trait_.clone()),
                "'s ",
                code(method.clone()),
                " for every implementation"
            ]),
            ProveError::CalledWithUnmet {
                callee,
                condition,
                reason,
                never,
                span,
                declared,
                fix,
            } => {
                let title = match never {
                    true => msg![code(condition.clone()), " is false here"],
                    false => msg!["can't tell ", code(condition.clone()), " holds here"],
                };
                let label = match reason {
                    Some(reason) => msg![code(callee.clone()), " is only called where it holds: ", reason.clone()],
                    None => msg![code(callee.clone()), " is only called where it holds"],
                };
                let d = Diagnostic::error(title)
                    .with_label(Label::primary(span.clone(), label))
                    .with_reason(msg![
                        "this function's ",
                        code("@contract"),
                        " says ",
                        code(callee.clone()),
                        " is called only where ",
                        code(declared.get_text().to_string()),
                        ", so it has to be known here"
                    ]);
                match fix {
                    Some(fix) => d.with_fix(fix.clone()),
                    None if *never => d,
                    None => d.with_advice(msg![
                        "check it first: ",
                        code(format!("if {condition} {{ … }}"))
                    ]),
                }
            }
            ProveError::UnfollowedWhere { span } => {
                Diagnostic::error(msg!["this ", code("@require"), " can't be checked"])
                    .with_label(Label::primary(span.clone(), "not followed"))
                    .with_reason(msg![
                        "a condition compares integers: parameters, their fields and properties, \
                         and numbers, added or taken away, with ",
                        code("<"),
                        ", ",
                        code("<="),
                        ", ",
                        code("=="),
                        ", ",
                        code("!="),
                        ", and ",
                        code("&&"),
                        "; or says a ",
                        code("bool"),
                        " property is true or false"
                    ])
            }
            ProveError::Unproven {
                func,
                condition,
                reason,
                never,
                span,
                declared,
                fix,
            } => {
                let title = match never {
                    true => msg![code(condition.clone()), " is false here"],
                    false => msg!["can't tell ", code(condition.clone()), " holds here"],
                };
                let d = Diagnostic::error(title)
                    .with_label(Label::primary(
                        span.clone(),
                        match reason {
                            Some(reason) => msg![code(func.clone()), " needs it: ", reason.clone()],
                            None => msg![code(func.clone()), " needs it"],
                        },
                    ))
                    .with_reason(msg![
                        code(func.clone()),
                        " only works where ",
                        code(declared.get_text().to_string()),
                        ", so it has to be known here"
                    ]);
                match fix {
                    Some(fix) => d.with_fix(fix.clone()),
                    // Known to be false: checking it would never let the call happen.
                    None if *never => d,
                    None => d.with_advice(msg![
                        "check it first: ",
                        code(format!("if {condition} {{ … }}"))
                    ]),
                }
            }
        }
    }
}
