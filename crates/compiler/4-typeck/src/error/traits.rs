use som_base::message::code;
use som_base::{Diagnostic, Fix, Label, Message, msg};
use som_lang::{LangStruct, LangTrait};

use super::TypeError;
use crate::contents::{Unfit, Why};

pub(super) fn diagnostic(error: &TypeError) -> Diagnostic {
    match error {
        TypeError::DeriveUnmet {
            attribute,
            trait_,
            needs,
            field,
            field_ty,
            span,
            field_span,
        } => {
            let d = Diagnostic::error(msg![
                code(format!("@{attribute}")),
                " needs every field to be ",
                code(needs.clone())
            ])
            .with_label(Label::primary(span.clone(), msg!["asked for here"]))
            .with_label(Label::secondary(
                field_span.clone(),
                msg![
                    code(field.clone()),
                    " is ",
                    field_ty.clone(),
                    ", which isn't"
                ],
            ));
            match attribute == trait_ {
                true => d,
                false => d.with_hint(msg!["for its ", code(format!("impl {trait_}"))]),
            }
        }
        TypeError::MissingTraitItem {
            missing,
            trait_,
            span,
            fix,
        } => {
            let first = missing.first().cloned().unwrap_or_default();
            let more = match missing.len() {
                0 | 1 => String::new(),
                n => format!(" and {} more", n - 1),
            };
            let items = if missing.len() == 1 { "it" } else { "them" };
            let mut d = Diagnostic::error(msg![
                "this implementation of ",
                code(trait_),
                " is missing ",
                code(first),
                more
            ])
            .with_label(Label::primary(span.clone(), "not everything is written"))
            .with_fix(Fix {
                title: msg![format!("write {items}")],
                edits: vec![fix.clone()],
            });
            if missing.len() > 1 {
                let rest: Vec<String> = missing.iter().skip(1).map(|m| format!("`{m}`")).collect();
                d = d.with_hint(format!("also missing {}", rest.join(", ")));
            }
            d
        }
        TypeError::NotInTrait {
            what,
            name,
            trait_,
            span,
        } => Diagnostic::error(msg![
            code(name),
            format!(" isn't a {what} of "),
            code(trait_)
        ])
        .with_label(Label::primary(span.clone(), "not in the trait"))
        .with_hint(msg![
            "put it in an ",
            code("impl"),
            " of its own, without the trait"
        ]),
        TypeError::ImplSignatureMismatch {
            name,
            expected,
            span,
            declared_at,
        } => Diagnostic::error(msg![code(name), " doesn't match the trait"])
            .with_label(Label::primary(
                span.clone(),
                msg!["the trait wants ", code(expected)],
            ))
            .with_label(Label::secondary(declared_at.clone(), "declared here")),
        TypeError::DoesNotImplement { ty, trait_, span } => {
            Diagnostic::error(msg![ty.clone(), " doesn't implement ", code(trait_)]).with_label(
                Label::primary(span.clone(), msg![code(trait_), " is needed here"]),
            )
        }
        TypeError::NotParallel { ty, found, span } => {
            let what = where_found(found);
            let why = match found.why {
                Why::Rc => " counts its copies for one thread only",
                Why::RawPointer => {
                    " has a raw pointer in it, and doesn't say other threads may use what that points to"
                }
                Why::Any => " may hold a value only one thread may use",
                Why::Unbounded => " may be a type only one thread may use",
                Why::Coroutine => " may hold a value only one thread may use, where it has stopped",
                Why::Unknown | Why::Reference | Why::Lent => {
                    " isn't known to be for more than one thread"
                }
            };
            let d = Diagnostic::error(msg![ty.clone(), " can't be used by more than one thread"])
                .with_label(Label::primary(
                    span.clone(),
                    msg![code(LangTrait::Parallel.name()), " is needed here"],
                ))
                .with_hint(msg![what, why]);
            match found.why {
                Why::Unbounded => d.with_hint(msg![
                    "ask it of the type parameter: ",
                    code(format!("{} is {}", found.held, LangTrait::Parallel.name()))
                ]),
                Why::RawPointer => d.with_hint(msg![
                    "if they may, say so above the struct it's in: ",
                    code(format!("@{}", LangTrait::Parallel.name()))
                ]),
                Why::Rc => d.with_hint(msg![
                    "an ",
                    code(LangStruct::Arc.name()),
                    " is the same, for any thread"
                ]),
                _ => d,
            }
        }
        TypeError::NotOwned { ty, found, span } => {
            let d = Diagnostic::error(msg![ty.clone(), " may not outlive what it borrows"])
                .with_label(Label::primary(
                    span.clone(),
                    msg![
                        code(LangTrait::Owned.name()),
                        " is needed here: no reference in it"
                    ],
                ));
            match found.why {
                Why::Lent => d
                    .with_hint(msg![
                        "a closure borrows what it captures, here ",
                        code(found.path.clone())
                    ])
                    .with_hint(msg!["give that itself, and a function to work on it"]),
                Why::Unbounded => d
                    .with_hint(msg![where_found(found), " may be a reference"])
                    .with_hint(msg![
                        "ask it of the type parameter: ",
                        code(format!("{} is {}", found.held, LangTrait::Owned.name()))
                    ]),
                Why::Any => d.with_hint(msg![where_found(found), " may hold a reference"]),
                Why::Unknown | Why::Coroutine => d.with_hint(msg![
                    where_found(found),
                    " isn't known to hold no reference"
                ]),
                Why::Reference | Why::RawPointer | Why::Rc => {
                    let d = match found.path.is_empty() && !found.within {
                        true => d,
                        false => d.with_hint(msg![where_found(found), " is a reference"]),
                    };
                    d.with_hint(msg![
                        "give the value itself, or share it in an ",
                        code(LangStruct::Arc.name())
                    ])
                }
            }
        }
        // `[true].product()`: `bool` has no `Multiply` or `One`. Said as what's missing, with
        // the trait it's needed for as the reason.
        TypeError::NothingImplements {
            trait_,
            near,
            needed_by,
            about,
            span,
        } => match near {
            Some((ty, missing)) if !missing.is_empty() => {
                let names = |joint: &str| {
                    missing
                        .iter()
                        .map(|m| format!("`{m}`"))
                        .collect::<Vec<_>>()
                        .join(joint)
                };
                Diagnostic::error(msg![ty.clone(), " doesn't implement ", names(" or ")])
                    .with_label(Label::primary(
                        span.clone(),
                        msg!["needed for what this gives"],
                    ))
                    .with_hint(msg![
                        "this gives a ",
                        code(trait_),
                        ", and ",
                        ty.clone(),
                        " is only one with ",
                        names(" and "),
                    ])
            }
            // `[1, 2].any()`: `any` without a test is only of `bool`s, which the trait says.
            _ => {
                let title = match needed_by {
                    Some(name) => msg![
                        code(name),
                        " can't be used here: it needs a ",
                        code(trait_),
                        ", and nothing is one"
                    ],
                    None => msg!["nothing is a ", code(trait_), ", which this needs"],
                };
                let diagnostic = Diagnostic::error(title).with_label(Label::primary(
                    span.clone(),
                    msg![code(trait_), " is needed here"],
                ));
                match about {
                    Some(about) => diagnostic.with_hint(msg![
                        code(trait_.split('<').next().unwrap_or(trait_)),
                        ": ",
                        about.clone()
                    ]),
                    None => diagnostic,
                }
            }
        },
        TypeError::MissingSuperImpl {
            ty,
            trait_,
            missing,
            span,
        } => Diagnostic::error(msg![
            ty.clone(),
            " implements ",
            code(trait_),
            " but not ",
            code(missing),
            ", which it builds on"
        ])
        .with_label(Label::primary(
            span.clone(),
            msg![code(trait_), " needs ", code(missing), " too"],
        ))
        .with_hint(msg![
            "add ",
            code(format!("impl {missing} for …")),
            " for the same type"
        ]),
        TypeError::TraitOnly {
            method,
            prop,
            trait_,
            instead,
            span,
        } => {
            let diagnostic = Diagnostic::error(msg![
                code(method),
                if *prop {
                    " is only read inside "
                } else {
                    " is only called through "
                },
                code(trait_)
            ])
            .with_label(Label::primary(
                span.clone(),
                msg![code(trait_), " doesn't mark it ", code("pub")],
            ));
            let call = match instead {
                Some(call) => msg!["write ", code(call), ", or mark it "],
                None => msg!["mark it "],
            };
            diagnostic.with_hint(msg![
                call,
                code(format!(
                    "pub {} {method}",
                    if *prop { "prop" } else { "fn" }
                )),
                " in ",
                code(trait_),
                if *prop {
                    " to read it on values"
                } else {
                    " to call it on values"
                }
            ])
        }
        TypeError::NotCalledSo {
            ty,
            signature,
            span,
        } => Diagnostic::error(msg![ty.clone(), " can't be called as ", code(signature)])
            .with_label(Label::primary(
                span.clone(),
                msg!["something called as ", code(signature), " is needed here"],
            )),
        TypeError::CopyWithMovedField {
            ty,
            field,
            field_ty,
            span,
        } => Diagnostic::error(msg![
            ty.clone(),
            " can't implement ",
            code(LangTrait::Copy.name())
        ])
        .with_label(Label::primary(
            span.clone(),
            msg![
                code(field.clone()),
                " is a ",
                field_ty.clone(),
                ", which is moved, not copied"
            ],
        )),
        TypeError::NotDisplay { ty, span } => {
            Diagnostic::error(msg![ty.clone(), " can't be written into text"])
                .with_label(Label::primary(
                    span.clone(),
                    msg!["it doesn't implement ", code(LangTrait::Display.name())],
                ))
                .with_hint(msg![
                    "implement ",
                    code(LangTrait::Display.name()),
                    " for it: ",
                    code("prop display_len"),
                    " says how many bytes its text takes, and ",
                    code("display"),
                    " writes them"
                ])
        }
        TypeError::DropOnCopy { ty, span } => Diagnostic::error(msg![
            ty.clone(),
            " can't implement ",
            code(LangTrait::Drop.name())
        ])
        .with_label(Label::primary(
            span.clone(),
            "its values are copied, so each copy would be dropped",
        )),
        TypeError::ShareOnCopy { ty, span } => Diagnostic::error(msg![
            ty.clone(),
            " can't implement ",
            code(LangTrait::Share.name())
        ])
        .with_label(Label::primary(
            span.clone(),
            msg![
                "it's ",
                code(LangTrait::Copy.name()),
                ": its copies are made bit for bit, so ",
                code("share"),
                " would never be called"
            ],
        )),
        TypeError::BuiltinImpl { ty, trait_, span } => {
            Diagnostic::error(msg![ty.clone(), " can't implement ", code(trait_)])
                .with_label(Label::primary(span.clone(), "its operators are built in"))
        }
        TypeError::NotAny {
            trait_,
            why,
            span,
            member,
        } => {
            let d = Diagnostic::error(msg![code(format!("any {trait_}")), " can't be a type"])
                .with_label(Label::primary(span.clone(), why.clone()));
            let d = match member {
                Some(at) => d.with_label(Label::secondary(at.clone(), "this is why")),
                None => d,
            };
            d.with_hint(msg![
                "a ",
                code("any"),
                "'s type is known only as the program runs, so each of the trait's methods has to take ",
                code("&self"),
                " or ",
                code("&mut self"),
                ", and nothing else of type ",
                code("Self"),
                "; a generic function, ",
                code(format!("fn f<T is {trait_}>")),
                ", takes any type that implements it"
            ])
        }
        _ => unreachable!("not one of traits and their implementations"),
    }
}

/// `ground.kids` holds `Rc<i32>`, which …
fn where_found(found: &Unfit) -> Message {
    let held = code(found.held.clone());
    match (found.path.is_empty(), found.within) {
        (true, false) => msg![held],
        (true, true) => msg!["it holds ", held, ", which"],
        (false, false) => msg![code(found.path.clone()), " is ", held, ", which"],
        (false, true) => msg![code(found.path.clone()), " holds ", held, ", which"],
    }
}
