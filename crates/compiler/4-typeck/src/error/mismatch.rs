use som_base::message::{Message, code};
use som_base::{Diagnostic, Fix, Label, msg};
use som_lang::LangTrait;

use super::{DiagnosticExt, NotForC, TypeError, Unused, optional_hints};

pub(super) fn diagnostic(error: &TypeError) -> Diagnostic {
    match error {
        TypeError::NotBorrowed {
            expected,
            found,
            field,
            span,
            expected_from,
            fix,
        } => {
            let label = if *field {
                msg![
                    "this is the field itself, ",
                    found.clone(),
                    "; a reference to it is expected"
                ]
            } else {
                msg![
                    "this is ",
                    found.clone(),
                    "; a reference to one is expected"
                ]
            };
            Diagnostic::error(msg![
                "expected ",
                expected.clone(),
                ", found ",
                found.clone()
            ])
            .with_label(Label::primary(span.clone(), label))
            .expected_from(expected_from, expected)
            .with_fix(fix.clone())
        }
        TypeError::Mismatch {
            expected,
            found,
            span,
            expected_from,
            fix,
            optional,
        } => {
            let d = Diagnostic::error(msg![
                "expected ",
                expected.clone(),
                ", found ",
                found.clone()
            ])
            .with_label(Label::primary(
                span.clone(),
                msg!["this is ", found.clone()],
            ))
            .expected_from(expected_from, expected)
            .with_optional_fix(fix);
            match optional {
                Some((object, variable)) => optional_hints(d, object, *variable),
                None => d,
            }
        }
        TypeError::OptionalReference {
            expected,
            found,
            span,
            expected_from,
            given_to_optional,
            fix,
        } => {
            let label = match given_to_optional {
                true => "this is a reference to an optional",
                false => "this is an optional reference",
            };
            Diagnostic::error(msg!["expected ", expected.clone(), ", found ", found.clone()])
                .with_label(Label::primary(span.clone(), label))
                .expected_from(expected_from, expected)
                .with_reason(msg![
                    code("&T?"),
                    " is an optional reference, ",
                    code("(&T)?"),
                    ", which may be ",
                    code("none"),
                    "; a reference to an optional is written ",
                    code("&(T?)")
                ])
                .with_optional_fix(fix)
        }
        TypeError::InvalidOperands {
            op,
            lhs,
            rhs,
            span,
            optional,
            implement,
            attribute,
            fix,
            takes,
        } => {
            let d = Diagnostic::error(msg![
                "can't apply ",
                code(op),
                " to ",
                lhs.clone(),
                " and ",
                rhs.clone()
            ]);
            match optional {
                Some((name, fallback, at)) => d
                    .with_label(Label::primary(
                        at.clone(),
                        msg![code(name), " might be ", code("none"), " here"],
                    ))
                    .with_advice(msg![
                        "check it first, as in ",
                        code(format!("if {name} {{ … }}")),
                        ", or give a fallback, as in ",
                        code(format!("({name} else {fallback})")),
                    ]),
                None if let Some((trait_, param)) = implement => {
                    let d = d
                        .with_label(Label::primary(span.clone(), ""))
                        .with_optional_fix(fix);
                    match param {
                        Some(param) => d.with_advice(msg![
                            "to use ",
                            code(op),
                            ", require it: ",
                            code(format!("{param} is {trait_}"))
                        ]),
                        None if let Some(attribute) = attribute => d.with_advice(msg![
                            "to give it ",
                            code(op),
                            " from its fields, mark it ",
                            code(format!("@{attribute}")),
                            ", or implement ",
                            code(*trait_),
                            " for it"
                        ]),
                        None => d.with_advice(msg![
                            "to give it ",
                            code(op),
                            ", implement ",
                            code(*trait_),
                            " for the type"
                        ]),
                    }
                }
                // `"ab" * 3`: it has the operator, with something else on the right.
                None if !takes.is_empty() => {
                    let mut hint = msg![lhs.clone(), " has ", code(op), " with "];
                    hint.push(Message::list(takes.iter().map(code), " or "));
                    hint.push(" on the right");
                    let d = d
                        .with_label(Label::primary(span.clone(), ""))
                        .with_reason(hint);
                    match fix {
                        Some(fix) => d.with_fix(fix.clone()),
                        None => d,
                    }
                }
                None => {
                    let d = d.with_label(Label::primary(span.clone(), ""));
                    match fix {
                        Some(fix) => d.with_fix(fix.clone()),
                        None => d,
                    }
                }
            }
        }
        TypeError::CannotDeref { ty: found, span } => {
            Diagnostic::error(msg!["can't dereference ", found.clone()]).with_label(
                Label::primary(span.clone(), "only references can be dereferenced"),
            )
        }
        TypeError::NotAStruct { ty: found, span } => {
            Diagnostic::error(msg![found.clone(), " isn't a struct"]).with_label(Label::primary(
                span.clone(),
                "only structs have fields and methods",
            ))
        }
        TypeError::ReferenceToReference { object, ty, span } => {
            Diagnostic::error(msg![code(object.clone()), " is a reference to a reference"])
                .with_label(Label::primary(
                    span.clone(),
                    msg![
                        "this is ",
                        ty.clone(),
                        ": fields are reached through one reference"
                    ],
                ))
                .with_reason(msg![
                    "it's likely made with ",
                    code("&"),
                    " or ",
                    code("&mut"),
                    " of something that's a reference already"
                ])
                .with_advice(msg!["leave that out"
                ])
                .with_advice(msg![
                    "to get a mutable reference from a call, give the variable its type: ",
                    code("let x: &mut T = …")
                ])
        }
        TypeError::MemberOfOptional {
            object,
            ty,
            variable,
            span,
        } => {
            let d = Diagnostic::error(msg![code(object.clone()), " might be ", code("none")])
                .with_label(Label::primary(
                    span.clone(),
                    msg![
                        "this is ",
                        ty.clone()
                    ],
                ));
            optional_hints(d, object, *variable)
        }
        TypeError::StrIsString { span } => Diagnostic::error(msg![
            "som writes ",
            code(som_lang::LangStruct::String.name()),
            ", not ",
            code("str")
        ])
        .with_label(Label::primary(
            span.clone(),
            msg!["text is ", code(som_lang::LangStruct::String.name())],
        ))
        .with_fix(Fix::change_to(
            span.clone(),
            som_lang::LangStruct::String.name(),
        )),
        TypeError::NotForC { ty, what, span } => {
            let d =
                Diagnostic::error(msg!["C can't take ", ty.clone()]).with_label(Label::primary(
                    span.clone(),
                    "C reads it as the number or pointer its format says",
                ));
            let text = span.get_text();
            match what {
                NotForC::Optional => d.with_reason(msg![
                    "C has no optionals"
                ])
                .with_advice(msg![
                    "check it first, as in ",
                    code(format!("if {text} {{ … }}")),
                    ", or give a fallback, as in ",
                    code(format!("({text} else 0)"))
                ]),
                NotForC::Reference => d.with_reason("C takes what it refers to").with_fix(Fix {
                    title: msg!["pass ", code(format!("*{text}"))],
                    edits: vec![(span.before(), "*".to_string())],
                }),
                NotForC::Other => d.with_reason(msg![
                    "C takes numbers, pointers and ",
                    code("cstr"),
                    " here"
                ])
                .with_advice(msg![
                    "to print it, use ",
                    code("println(\"{…}\")")
                ]),
            }
        }
        // `string::from(path)` of a `path` that's a `string` already.
        TypeError::StrToC { span, for_c: false } => {
            let text = span.get_text();
            Diagnostic::error(msg![
                "expected ",
                code("cstr"),
                ", found ",
                code(som_lang::LangStruct::String.name())
            ])
            .with_label(Label::primary(
                span.clone(),
                msg!["this is a ", code(som_lang::LangStruct::String.name()), " already"],
            ))
            .with_advice(msg![
                "where a ",
                code(som_lang::LangStruct::String.name()),
                " is wanted, pass it as it is; ",
                code(format!("Share::share(&{text})")),
                " makes a copy, and ",
                code(format!("{text}.c_str")),
                " a ",
                code("cstr"),
                " of it"
            ])
        }
        TypeError::StrToC { span, for_c: true } => {
            let d = Diagnostic::error(msg![
                "C can't take ",
                code(som_lang::LangStruct::String.name())
            ])
            .with_label(Label::primary(span.clone(), "C takes a `cstr`"))
            .with_advice(msg![
                "pass its ",
                code(".c_str"),
                ", valid as long as the string is; a literal becomes a ",
                code("cstr"),
                " by itself"
            ]);
            // A name, or a path through fields: `.c_str` goes straight after it.
            let text = span.get_text();
            let plain = text
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '.');
            if plain {
                d.with_fix(Fix {
                    title: msg!["pass ", code(format!("{text}.c_str"))],
                    edits: vec![(span.after(), ".c_str".to_string())],
                })
            } else {
                d
            }
        }
        TypeError::ReturnsImpossible { name, at_end, span } => {
            let label = match at_end {
                true => "this end can be reached",
                false => "it returns here",
            };
            Diagnostic::error(msg![
                code(name),
                " returns, but says ",
                code(format!("-> {}", som_lang::Builtin::Impossible.name()))
            ])
            .with_label(Label::primary(span.clone(), label))
            .with_advice(msg![
                "end every path in what never returns, like ",
                code("panic(\"why\")"),
                ", ",
                code(som_lang::Builtin::Impossible.name()),
                " or a ",
                code("loop"),
                " without a ",
                code("break")
            ])
        }
        TypeError::MissingReturn { ty, span, returns } => {
            let d = Diagnostic::error(msg!["not every path returns ", ty.clone()]).with_label(
                Label::primary(span.clone(), "this end can be reached without a value"),
            );
            let d = match returns {
                Some(at) => d.with_label(Label::secondary(at.clone(), "declared to return this")),
                None => d,
            };
            d.with_advice(msg![
                "end every path in ",
                code("return"),
                ", or end the function with a value"
            ])
        }
        TypeError::ReturnWithoutValue { ty, span } => {
            Diagnostic::error(msg![code("return"), " needs a value here"]).with_label(
                Label::primary(span.clone(), msg!["the function returns ", ty.clone()]),
            )
        }
        TypeError::LiteralOutOfRange {
            value,
            ty,
            max,
            min,
            span,
            type_arg,
        } => {
            let limit = match *value < 0 {
                true => msg!["the smallest ", code(ty), " is ", code(min.to_string())],
                false => msg!["the largest ", code(ty), " is ", code(max.to_string())],
            };
            let error =
                Diagnostic::error(msg![code(value.to_string()), " doesn't fit in ", code(ty)])
                    .with_label(Label::primary(span.clone(), limit));
            match type_arg {
                true => error,
                false => error.with_advice(msg![
                    "to wrap it on purpose, convert it: ",
                    code(format!("{value} as {ty}"))
                ]),
            }
        }
        TypeError::UsesWithoutDistinct { ty, span } => Diagnostic::error(msg![
            code(ty),
            " isn't made like another type, so it has no methods of one to use"
        ])
        .with_label(Label::primary(span.clone(), "used here"))
        .with_advice(msg!["a type made like another is written ", code(format!("type {ty} = distinct Vec3;"))]),
        TypeError::MemberTypeUnwritten { name, span } => Diagnostic::error(msg![
            code(name),
            " is only on some instances, so it has to say what it returns"
        ])
        .with_label(Label::primary(span.clone(), "its type isn't written, and its body can't say it here"))
        .with_reason(msg![
            "its body uses what only those instances have, so it's checked for each of them, after it's used"
        ])
        .with_advice(msg![
            "write the type, ",
            code(format!("pub prop {name}: f32 = …")),
            " or ",
            code("-> f32")
        ]),
        TypeError::FieldsBoundMisplaced { name, span } => Diagnostic::error(msg![
            "a bound on ",
            code(name),
            "'s fields is only for the impls of an attribute's types"
        ])
        .with_label(Label::primary(span.clone(), "bound here"))
        .with_advice(msg![
            "write the impl for each type marked with an attribute: ",
            code("@for T in @Eq { impl Eq for T where T is @fields Eq { … } }"),
            "; elsewhere, bound the type itself, ",
            code(format!("{name} is Eq"))
        ]),
        TypeError::OtherClosure { span, wanted_at } => {
            let d = Diagnostic::error("each closure is a type of its own")
                .with_label(Label::primary(span.clone(), "another closure than the one wanted here"));
            let d = match wanted_at {
                Some(at) => d.with_label(Label::secondary(at.clone(), "the one wanted, written here")),
                None => d,
            };
            d.with_reason(msg![
                "what holds one closure can't hold another"
            ])
            .with_advice(msg![
                "give this one its own (another ",
                code("Kernel"),
                ", say), or write the closure once, in a variable, and use it in both places"
            ])
        }
        TypeError::CapturesForFn { span, captures: (name, at) } => {
            Diagnostic::error("a closure that captures a variable can't be a function")
                .with_label(Label::primary(span.clone(), "a function is expected here"))
                .with_label(Label::secondary(at.clone(), msg!["it captures ", code(name)]))
                .with_reason(msg![
                    "only one that uses nothing but its parameters can"
                ])
                .with_advice(msg!["give it what it needs \
                     another way, as C does through a callback's ",
                    code("userdata"),
                    " pointer"
                ])
        }
        TypeError::LiteralNotExact { value, ty, nearest, span } => {
            Diagnostic::error(msg![code(value.to_string()), " isn't exactly an ", code(ty)])
                .with_label(Label::primary(span.clone(), msg!["the nearest ", code(ty), " is ", code(nearest)]))
                .with_advice(msg!["to round it on purpose, write it as a float: ", code(format!("{value}.0"))])
        }
        TypeError::CannotNegate { ty, span } => {
            Diagnostic::error(msg!["can't negate ", ty.clone()]).with_label(Label::primary(
                span.clone(),
                "only signed integers and floats have a `-`",
            ))
        }
        TypeError::CannotFlipBits { ty, span } => {
            Diagnostic::error(msg!["can't flip the bits of ", ty.clone()])
                .with_label(Label::primary(span.clone(), "only integers have a `~`"))
        }
        TypeError::ShiftPastWidth {
            ty,
            bits,
            amount,
            left,
            span,
            fix,
        } => {
            let diagnostic = Diagnostic::error(msg![
                "shifting ",
                code(ty.clone()),
                format!(" by {amount} leaves none of its bits")
            ])
            .with_label(Label::primary(
                span.clone(),
                msg!["a ", code(ty.clone()), format!(" has {bits} bits")],
            ));
            match (left, fix) {
                (true, Some(fix)) => diagnostic.with_fix(fix.clone()),
                (true, None) => diagnostic.with_reason("no integer type is wide enough for that"),
                (false, _) => {
                    diagnostic.with_advice(format!("shift it by less than {bits}"))
                    .with_reason(format!("by more, what's left is all 0s, or all 1s for a negative number"))
                }
            }
        }
        TypeError::InvalidCast { from, to, span } => {
            Diagnostic::error(msg!["can't convert ", from.clone(), " to ", to.clone()]).with_label(
                Label::primary(span.clone(), msg!["numbers convert with ", code("as"), ", and so do types with a ", code(LangTrait::Cast.name()), " or a ", code(LangTrait::From.name())]),
            )
        }
        TypeError::InvalidTryCast { from, to, span, why } => {
            let d = Diagnostic::error(msg!["can't ask ", from.clone(), " for ", to.clone()])
                .with_label(Label::primary(
                    span.clone(),
                    msg![code("as?"), " asks a reference to an ", code("any"), " what it holds, and a type with ", code(LangTrait::Downcast.name()), " what it is"],
                ));
            match why {
                Some(why) => d.with_advice(why.clone()),
                None => d,
            }
        }
        TypeError::NotIterable { ty, span, text } => {
            let d = Diagnostic::error(msg!["can't loop over ", ty.clone()]).with_label(
                Label::primary(
                    span.clone(),
                    msg![
                        code("for"),
                        " goes through ranges, arrays, slices and what implements ",
                        code(LangTrait::IterRef.name()),
                        " or ",
                        code(LangTrait::Iterator.name())
                    ],
                ),
            );
            if *text {
                d.with_advice(msg!["to loop over its bytes, use ", code("bytes()")])
            } else {
                d
            }
        }
        TypeError::ArrayOfOneRange {
            span,
            range,
            including,
        } => {
            let d = Diagnostic::error(msg![
                code(format!("[{range}]")),
                " is an array of one range, not the numbers in it"
            ])
            .with_label(Label::primary(span.clone(), "one value: a range"))
            .with_fix(Fix::change_to(span.clone(), format!("({range})")));
            match including {
                Some(including) => {
                    d.with_advice(msg!["up to and including its end: ", code(format!("({including})"))])
                }
                None => d,
            }
        }
        TypeError::OpenRange { span } => Diagnostic::error("this range needs both ends")
            .with_label(Label::primary(
                span.clone(),
                "where it starts or stops isn't known here",
            ))
            .with_reason(msg![
                "only ",
                code("slice"),
                " knows where a range like ",
                code("1.."),
                " ends"
            ]),
        TypeError::DerefSlice { span } => Diagnostic::error("can't dereference a slice")
            .with_label(Label::primary(
                span.clone(),
                "how many elements it views isn't fixed",
            ))
            .with_advice(msg!["use its methods instead, like ", code("get")]),
        TypeError::NotCopyable { ty, span, repeat } => {
            let (message, hint) = if *repeat {
                (
                    msg!["can't make copies of ", ty.clone()],
                    msg!["write each element out, as in ", code("[a, b, c]")],
                )
            } else {
                (
                    msg!["can't copy ", ty.clone(), " out of the array"],
                    msg!["borrow the element instead, with ", code("get_ref")],
                )
            };
            let d = Diagnostic::error(message)
                .with_label(Label::primary(
                    span.clone(),
                    "its values move rather than copy",
                ))
                .with_advice(hint);
            match &*span.get_text() == "get" {
                true => d.with_fix(Fix::change_to(span.clone(), "get_ref")),
                false => d,
            }
        }
        TypeError::OptionalBoolCondition { span } => {
            Diagnostic::error(msg!["can't use a ", code("bool?"), " as a condition"])
                .with_label(Label::primary(
                    span.clone(),
                    "this could mean it holds a value, or that it's true",
                ))
                .with_advice(msg![
                    "write ",
                    code("!= none"),
                    " to check for a value, or ",
                    code("== true"),
                    " to check that it's true"
                ])
        }
        TypeError::NotOptional { ty, span } => {
            Diagnostic::error(msg!["expected an optional, found ", ty.clone()]).with_label(
                Label::primary(
                    span.clone(),
                    msg!["this is ", ty.clone(), ", which always has a value"],
                ),
            )
        }
        TypeError::NoneAsPointer {
            ty,
            span,
            expected_from,
        } => Diagnostic::error(msg![code("none"), " isn't a pointer"])
            .with_label(Label::primary(
                span.clone(),
                msg![ty.clone(), " expected, which ", code("none"), " can't be"],
            ))
            .expected_from(expected_from, ty)
            .with_reason(msg![
                code("none"),
                " is an optional without a value; a null pointer is ",
                code("som::mem::null()")
            ])
            .with_fix(Fix::change_to(span.clone(), "som::mem::null()")),
        TypeError::ClosureParamCount { takes, given, called, span } => {
            let count = |n: usize| format!("{n} {}", if n == 1 { "parameter" } else { "parameters" });
            let names: Vec<String> = (0..*given).map(|i| ((b'a' + i as u8) as char).to_string()).collect();
            let written = match given {
                1 => format!("{} => …", names[0]),
                _ => format!("({}) => …", names.join(", ")),
            };
            Diagnostic::error(msg![
                "this closure takes ",
                count(*takes),
                ", but it's called with ",
                given.to_string()
            ])
            .with_label(Label::primary(span.clone(), msg!["called as ", code(called)]))
            .with_advice(msg!["take ", count(*given), ": ", code(written)])
        }
        TypeError::CannotInfer { span } => {
            Diagnostic::error("can't infer the type of this expression")
                .with_label(Label::primary(span.clone(), "nothing here says what it is"))
                .with_advice("add a type annotation")
        }
        TypeError::IndexNotArray { ty, span, get } => {
            Diagnostic::error(msg!["can't index ", ty.clone(), " with ", code("[]")])
                .with_label(Label::primary(
                    span.clone(),
                    msg![
                        "not an array, and it doesn't implement ",
                        code(LangTrait::Index.name())
                    ],
                ))
                .with_advice(msg!["use ", code(get.clone()), ", which returns an optional"])
        }
        TypeError::EachNotList { ty, span } => {
            Diagnostic::error(msg![code("each"), " of ", ty.clone(), ", which has no elements"])
                .with_label(Label::primary(
                    span.clone(),
                    msg![
                        "not an array or slice, and it doesn't implement ",
                        code(LangTrait::Index.name())
                    ],
                ))
                .with_reason(msg![
                    code("each"),
                    " says something of every element: ",
                    code("@contract each .places < .len")
                ])
        }
        TypeError::IndexOutOfBounds { index, len, span } => {
            Diagnostic::error(msg!["index ", code(index.to_string()), " is out of bounds"])
                .with_label(Label::primary(
                    span.clone(),
                    format!(
                        "the array has {len} element{}",
                        if *len == 1 { "" } else { "s" }
                    ),
                ))
        }
        TypeError::TupleIndex {
            index: Some(index),
            len,
            span,
        } => Diagnostic::error(msg!["index ", code(index.to_string()), " is out of bounds"])
            .with_label(Label::primary(
                span.clone(),
                format!("the tuple holds {len} values"),
            ))
            .with_reason(msg![
                "its values are ",
                code("[0]"),
                " to ",
                code(format!("[{}]", len - 1))
            ]),
        TypeError::TupleIndex {
            index: None, span, ..
        } => Diagnostic::error("a tuple's index has to be a number written out")
            .with_label(Label::primary(
                span.clone(),
                "each of its values can have a type of its own",
            ))
            .with_advice(msg![
                "write which one, ",
                code("[0]"),
                ", or use an array, whose values all have one type"
            ]),
        TypeError::IndexUnknownLength { len, span, get } => {
            Diagnostic::error("can't tell this index is in bounds")
                .with_label(Label::primary(
                    span.clone(),
                    msg![
                        "the array's length, ",
                        code(len.clone()),
                        ", isn't known here"
                    ],
                ))
                .with_advice(msg!["use ", code(get.clone()), ", which returns an optional"])
        }
        TypeError::UnusedValue { kind, span } => match kind {
            Unused::Comparison(assignment) => {
                Diagnostic::error("the comparison's result is never used")
                    .with_label(Label::primary(
                        span.clone(),
                        "this compares, it doesn't assign",
                    ))
                    .with_fix(Fix::replace(
                        msg!["assign instead: ", code(assignment.clone())],
                        span.clone(),
                        assignment.clone(),
                    ))
            }
            Unused::Failure => Diagnostic::error("this can fail, and nothing looks at whether it does")
                .with_label(Label::primary(span.clone(), "a failure here would go unseen"))
                .with_advice(msg![
                    "pass the failure on with ",
                    code("?"),
                    ", or say what to do instead with ",
                    code("else …")
                ])
                .with_fix(Fix::replace(msg!["pass it on: ", code("?")], span.after(), "?")),
            Unused::Task => Diagnostic::error("this task is dropped right away, so it may never be done")
                .with_label(Label::primary(span.clone(), "nothing keeps it"))
                .with_advice(msg![
                    "keep it until it's done: ",
                    code("let task = …"),
                    ", then ",
                    code("task.poll()"),
                    " or ",
                    code("task.finish()")
                ]),
            Unused::Value => Diagnostic::error("this value is never used")
                .with_label(Label::primary(
                    span.clone(),
                    "working it out does nothing else",
                ))
                .with_advice(msg![
                    "use it, or if dropping it is the point, ",
                    code("drop(…)"),
                    " it"
                ]),
        },
        TypeError::BreakOutsideLoop { keyword, span } => {
            Diagnostic::error(msg![code(*keyword), " outside of a loop"]).with_label(
                Label::primary(
                    span.clone(),
                    msg![
                        "only inside a ",
                        code("loop"),
                        ", ",
                        code("while"),
                        " or ",
                        code("for")
                    ],
                ),
            )
        }
        _ => unreachable!("not one of values of the wrong type"),
    }
}
