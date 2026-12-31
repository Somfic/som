use som_base::message::{code, field, struct_name, var};
use som_base::{Diagnostic, Fix, Label, msg};
use som_lang::LangTrait;

use super::TypeError;

pub(super) fn diagnostic(error: &TypeError) -> Diagnostic {
    match error {
        TypeError::CaptureChanged {
            name,
            span,
            moved,
            parallel,
        } => {
            let (what, label) = match moved {
                true => ("moved", "moved here"),
                false => ("changed", "changed here"),
            };
            if *parallel {
                return Diagnostic::error(msg![
                    var(name),
                    format!(" can't be {what} by more than one core at a time")
                ])
                .with_label(Label::primary(span.clone(), label))
                .with_reason(msg![
                    "a ",
                    code("@parallel for"),
                    " only changes the value it's at, and reads what's around it"
                ])
                .with_advice(msg![
                    "to add values up, make them with ",
                    code("parallel::map"),
                    ", then add them up in a plain ",
                    code("for")
                ]);
            }
            Diagnostic::error(msg![
                var(name),
                format!(" can't be {what} inside a closure")
            ])
            .with_label(Label::primary(span.clone(), label))
            .with_reason("a closure only reads the variables around it")
        }
        TypeError::NotMutable {
            name,
            span,
            declared_at,
            borrow,
        } => {
            let label = if *borrow {
                "borrowed as mutable here"
            } else {
                "assigned here"
            };
            let d = Diagnostic::error(msg![var(name), " isn't mutable"])
                .with_label(Label::primary(span.clone(), label))
                .with_label(Label::secondary(
                    declared_at.clone(),
                    msg!["declared without ", code("mut")],
                ));
            // A method's `self`, taken by value: what it changes is its own copy, gone
            // when it returns. Changing what it's called on takes `&mut self`.
            let source = declared_at.source.content();
            let end = (declared_at.start_offset + declared_at.length).min(source.len());
            let typed = source[end..].trim_start().starts_with(':');
            if name == som_lang::SELF_VALUE && !typed {
                d.with_reason(msg![
                    code("mut self"),
                    " would change the method's own copy, gone when it returns"
                ])
                .with_fix(Fix::replace(
                    msg!["take it by mutable reference: ", code("&mut self")],
                    declared_at.clone(),
                    "&mut self",
                ))
            } else {
                d.with_fix(Fix::replace(
                    msg!["make ", var(name), " mutable"],
                    declared_at.clone(),
                    format!("mut {name}"),
                ))
            }
        }
        TypeError::BehindSharedReference { span, borrow } => {
            let message = if *borrow {
                "can't borrow as mutable through a `&` reference"
            } else {
                "can't assign through a `&` reference"
            };
            Diagnostic::error(message)
                .with_label(Label::primary(
                    span.clone(),
                    "this is behind a `&` reference",
                ))
                .with_reason(msg!["changing it needs a ", code("&mut"), " reference"])
        }
        TypeError::AssignToProp {
            name,
            span,
            field: hidden,
        } => match hidden {
            Some((owner, hidden)) => Diagnostic::error(msg![
                "can't assign to ",
                field(name.clone()),
                ": it's read-only here"
            ])
            .with_label(Label::primary(
                span.clone(),
                msg!["this is the property ", field(name.clone())],
            ))
            .with_label(Label::secondary(
                hidden.defined_at.clone(),
                msg![
                    "the field ",
                    field(name.clone()),
                    " can't be seen from here"
                ],
            ))
            .with_advice(msg![
                "change it through one of ",
                struct_name(owner.clone()),
                "'s methods"
            ]),
            None => Diagnostic::error(msg!["can't assign to property ", field(name.clone())])
                .with_label(Label::primary(span.clone(), "this is a property"))
                .with_reason("a property is worked out when it's read; there's nothing to assign to"),
        },
        TypeError::InvalidAssignTarget { span } => {
            Diagnostic::error("can't assign to this expression").with_label(Label::primary(
                span.clone(),
                "only a variable, field or dereference can be assigned to",
            ))
        }
        TypeError::SharedChanged { span, borrow } => {
            let what = if *borrow {
                "can't borrow what an `Rc<T>` shares as mutable"
            } else {
                "can't change what an `Rc<T>` shares"
            };
            Diagnostic::error(what)
                .with_label(Label::primary(span.clone(), "every copy of it sees this"))
                .with_advice(msg![
                    "make a changed copy and share that: ",
                    code("Rc::new(…)")
                ])
        }
        TypeError::ReadOnlyStr { span } => {
            Diagnostic::error(msg!["can't change the bytes of a ", code(som_lang::LangStruct::String.name())])
                .with_label(Label::primary(span.clone(), "text can only be read"))
        }
        TypeError::ReadOnlySlice { span } => {
            Diagnostic::error(msg!["can't change the elements of a ", code("[T]")])
                .with_label(Label::primary(span.clone(), "this slice can only read"))
                .with_reason(msg!["changing them needs a ", code("&mut [T]")])
        }
        TypeError::SliceIndexWrite { ty, span, instead } => {
            Diagnostic::error(msg![ty.clone(), " can't be set by index"])
                .with_label(Label::primary(
                    span.clone(),
                    "what's there is only known when the program runs: this might miss",
                ))
                .with_advice(msg![
                    "use ",
                    code(instead.clone()),
                    ", which says whether it's there"
                ])
        }
        TypeError::MoveOutOfReference {
            place,
            ty,
            span,
            fix,
        } => {
            let d = Diagnostic::error(msg![
                "can't move ",
                code(place.clone()),
                " out of a reference"
            ])
            .with_label(Label::primary(
                span.clone(),
                msg![ty.clone(), " may be a type that moves, not copies"],
            ))
            .with_advice(msg![
                "borrow it instead, or require that it copies with ",
                code(LangTrait::Copy.name())
            ]);
            match fix {
                Some(fix) => d.with_fix(fix.clone()),
                None => d,
            }
        }
        TypeError::ConstChanged {
            name,
            span,
            defined_at,
            borrow,
        } => {
            let label = match borrow {
                true => "borrowed as mutable here",
                false => "changed here",
            };
            Diagnostic::error(msg!["constant ", var(name), " can't be changed"])
                .with_label(Label::primary(span.clone(), label))
                .with_label(Label::secondary(defined_at.clone(), "defined here"))
                .with_advice(msg![
                    "for a value that changes, copy it into a variable: ",
                    code(format!("let mut value = {name};"))
                ])
        }
        TypeError::ReceiverBehindReference { ty, span } => Diagnostic::error(msg![
            "the method takes the ",
            ty.clone(),
            " itself, but this is a reference to one"
        ])
        .with_label(Label::primary(
            span.clone(),
            "it can't be moved out of the reference",
        ))
        .with_advice(msg!["have the method take ", code("self: &…"), " instead"]),
        _ => unreachable!(
            "not one of changing what can't be changed, and moving what can't be moved"
        ),
    }
}
