use som_base::message::{Message, Part, code, func, struct_name, ty, var};
use som_base::{Diagnostic, Fix, Label, Span, msg};

#[derive(Debug, Clone)]
pub enum ResolveError {
    /// `impl [i32; 3] { … }`: methods for a type that's neither a struct nor a built-in one.
    MethodsOnType { ty: String, span: Span },
    /// `impl i32 { … }` in a program: only the standard library (or library) a type is
    /// from gives it methods of its own. `unit` is where it's from.
    MethodsOnForeignType {
        ty: String,
        unit: String,
        span: Span,
    },
    /// `impl Display for List<i32>` in a program: an implementation needs the trait or the
    /// type to be its own, so a library checked once means the same to every program.
    ForeignImpl {
        trait_: String,
        ty: String,
        span: Span,
    },
    /// A function, struct, alias or trait used where it can't be seen: private to another
    /// file or type, or only visible in another module.
    NotVisible {
        name: String,
        span: Span,
        hidden: crate::visibility::Hidden,
    },
    UnboundVariable {
        name: String,
        span: Span,
        help: Option<Message>,
        /// Changes that would fix it: the suggested name, or a `use`.
        fixes: Vec<Fix>,
    },
    UnknownFunction {
        name: String,
        span: Span,
        help: Option<Message>,
        fixes: Vec<Fix>,
    },
    UnknownStruct {
        name: String,
        span: Span,
        help: Option<Message>,
        fixes: Vec<Fix>,
    },
    UnknownType {
        name: String,
        span: Span,
        help: Option<Message>,
        fixes: Vec<Fix>,
    },
    UnknownTrait {
        name: String,
        span: Span,
        help: Option<Message>,
        fixes: Vec<Fix>,
    },
    /// `@Eqq` above a struct, or `@for T in @Eqq`: no attribute `Eqq` is in scope.
    UnknownAttribute {
        name: String,
        span: Span,
        help: Option<Message>,
        fixes: Vec<Fix>,
    },
    /// `@Range(0, 10)` above a struct, where it's for fields.
    AttributeMisplaced {
        name: String,
        place: AttributePlace,
        on: som_ast::AttributeTargets,
        span: Span,
    },
    /// `@Eq()`: a trait has nothing to be given.
    AttributeTakesNothing { name: String, span: Span },
    /// `@Range` alone, whose fields `needs` have no default.
    AttributeNeeds { name: String, needs: Vec<String>, span: Span },
    /// `f(x: 1)`: only a variant's values are given by name; a function's go by position.
    NamedArguments { name: String, span: Span },
    DuplicateDefinition {
        name: String,
        span: Span,
        previous: Span,
    },
    /// `prop x: i32` on a struct with a field `x` as visible: `p.x` couldn't say which.
    PropNamedLikeField {
        name: String,
        span: Span,
        field: Span,
    },
    /// `prop len<T> -> …`: a property can't have type parameters of its own.
    PropGenerics { span: Span },
    /// `c::puts(…)` in a module without `extern "c"`.
    LibraryNotDeclared {
        library: String,
        span: Span,
        fix: Fix,
    },
    /// `@const DOUBLE = n * 2;` in a function: a constant's value can't name its locals.
    ConstNotKnown { span: Span },
    /// `@test` on a method: a test is a function of its own.
    TestIsMethod { span: Span },
    /// `@builtin` in a function the compiler doesn't make.
    NotBuiltin { span: Span },
    /// `parses_hex()` where `parses_hex` is a `@test`: only the test runner calls one.
    TestCalled {
        name: String,
        span: Span,
        defined_at: Span,
    },
    /// `@const A = B; const B = A;`: a constant made of itself.
    ConstCycle { name: String, span: Span },
    /// `first::return` of `fn first<T>(…)`: the type written there depends on its parameters.
    PartOfGeneric { owner: String, span: Span },
    /// `parse::return` where several functions are called `parse`: which one's isn't said.
    PartOfOverloaded { owner: String, span: Span },
    /// `test::return` of a function that doesn't say what it gives.
    NoReturnType { owner: String, span: Span },
    /// `test::b` of a function with no parameter `b`.
    UnknownPart {
        owner: String,
        part: String,
        kind: &'static str,
        available: Vec<String>,
        span: Span,
    },
    /// `break x;` or `continue x;` where `x` isn't a `for` loop's variable.
    NotALoop {
        keyword: &'static str,
        name: String,
        span: Span,
        defined_at: Span,
    },
}

/// What an attribute is written above.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttributePlace {
    Struct,
    Enum,
    Field,
}

impl ResolveError {
    pub fn to_diagnostic(&self) -> Diagnostic {
        type Parts<'a> = (&'a str, Part, &'a Span, &'a Option<Message>, &'a Vec<Fix>);
        let (what, name, span, help, fixes): Parts = match self {
            ResolveError::UnboundVariable {
                name,
                span,
                help,
                fixes,
            } => ("variable", var(name), span, help, fixes),
            ResolveError::UnknownFunction {
                name,
                span,
                help,
                fixes,
            } => ("function", func(name), span, help, fixes),
            ResolveError::UnknownStruct {
                name,
                span,
                help,
                fixes,
            } => ("struct", struct_name(name), span, help, fixes),
            ResolveError::UnknownType {
                name,
                span,
                help,
                fixes,
            } => ("type", ty(name), span, help, fixes),
            ResolveError::UnknownTrait {
                name,
                span,
                help,
                fixes,
            } => ("trait", ty(name), span, help, fixes),
            ResolveError::UnknownAttribute {
                name,
                span,
                help,
                fixes,
            } => ("attribute", code(format!("@{name}")), span, help, fixes),
            ResolveError::NotVisible { name, span, hidden } => {
                return crate::visibility::diagnostic(name, span, hidden);
            }
            ResolveError::PartOfGeneric { owner, span } => {
                return Diagnostic::error(msg![
                    "cannot name a part of ",
                    code(owner.clone()),
                    " as a type"
                ])
                .with_label(Label::primary(
                    span.clone(),
                    "it has type parameters, which the type written there can depend on",
                ));
            }
            ResolveError::PartOfOverloaded { owner, span } => {
                return Diagnostic::error(msg![
                    "cannot name a part of ",
                    func(owner.clone()),
                    " as a type"
                ])
                .with_label(Label::primary(
                    span.clone(),
                    "several functions have this name, and it doesn't say which",
                ));
            }
            ResolveError::NoReturnType { owner, span } => {
                return Diagnostic::error(msg![func(owner.clone()), " doesn't say what it returns"])
                    .with_label(Label::primary(span.clone(), "it has no `->`, so there's no type here"));
            }
            ResolveError::UnknownPart {
                owner,
                part,
                kind,
                available,
                span,
            } => {
                let mut d = Diagnostic::error(msg![
                    func(owner.clone()),
                    " has no ",
                    *kind,
                    " ",
                    code(part.clone())
                ])
                .with_label(Label::primary(span.clone(), format!("not one of its {kind}s")));
                if !available.is_empty() {
                    let mut hint = msg!["it has "];
                    hint.push(Message::list(available.iter().map(|a| code(a.clone())), " and "));
                    d = d.with_hint(hint);
                }
                return d;
            }
            ResolveError::MethodsOnType { ty, span } => {
                return Diagnostic::error(msg!["cannot add methods to ", code(ty.clone())])
                    .with_label(Label::primary(
                        span.clone(),
                        "only structs and built-in types like `i32` have methods of their own",
                    ))
                    .with_hint("a trait can still be implemented for it");
            }
            ResolveError::MethodsOnForeignType { ty, unit, span } => {
                return Diagnostic::error(msg!["cannot add methods to ", code(ty.clone())])
                    .with_label(Label::primary(
                        span.clone(),
                        format!("it's from {}, which alone gives it methods", unit_name(unit)),
                    ))
                    .with_hint("a trait of your own can still be implemented for it");
            }
            ResolveError::ForeignImpl { trait_, ty, span } => {
                return Diagnostic::error(msg![
                    "cannot implement ",
                    code(trait_.clone()),
                    " for ",
                    code(ty.clone())
                ])
                .with_label(Label::primary(
                    span.clone(),
                    "neither the trait nor the type is this program's own",
                ))
                .with_hint(
                    "implement it for a struct of your own holding the value, \
                     or implement a trait of your own for it",
                );
            }
            ResolveError::DuplicateDefinition {
                name,
                span,
                previous,
            } => {
                return Diagnostic::error(msg![var(name), " is defined more than once"])
                    .with_label(Label::primary(span.clone(), "redefined here"))
                    .with_label(Label::secondary(previous.clone(), "first defined here"));
            }
            ResolveError::PropNamedLikeField { name, span, field } => {
                return Diagnostic::error(msg![
                    "property ",
                    var(name),
                    " has the same name as a field"
                ])
                .with_label(Label::primary(span.clone(), "property defined here"))
                .with_label(Label::secondary(field.clone(), "field defined here"))
                .with_hint(msg![
                    "both are read as ",
                    code(format!("x.{name}")),
                    "; rename one, or make the property more visible than the field, so code that can't see the field reads the property"
                ]);
            }
            ResolveError::PropGenerics { span } => {
                return Diagnostic::error("a property can't have type parameters")
                    .with_label(Label::primary(span.clone(), "type parameters here"))
                    .with_hint(msg![
                        "for one with type parameters, use a method: ",
                        code("fn")
                    ]);
            }
            ResolveError::LibraryNotDeclared { library, span, fix } => {
                return Diagnostic::error(msg![code(library.clone()), " isn't declared here"])
                    .with_label(Label::primary(
                        span.clone(),
                        msg![
                            "a library is used where its ",
                            code(format!("extern \"{library}\"")),
                            " is"
                        ],
                    ))
                    .with_fix(fix.clone());
            }
            ResolveError::AttributeMisplaced { name, place, on, span } => {
                let allowed = [(on.structs, "a struct"), (on.enums, "an enum"), (on.fields, "a field")];
                let allowed = (allowed.into_iter()).filter(|(on, _)| *on).map(|(_, what)| Part::from(what));
                let (what, target) = match place {
                    AttributePlace::Struct => ("a struct", "Struct"),
                    AttributePlace::Enum => ("an enum", "Enum"),
                    AttributePlace::Field => ("a field", "Field"),
                };
                let mut label = msg!["it's for "];
                label.push(Message::list(allowed, " or "));
                return Diagnostic::error(msg![code(format!("@{name}")), " can't be above ", what])
                    .with_label(Label::primary(span.clone(), label))
                    .with_hint(msg!["what it's for is said where it's declared: ", code(format!("@attribute({target})"))]);
            }
            ResolveError::AttributeTakesNothing { name, span } => {
                return Diagnostic::error(msg![code(format!("@{name}")), " takes nothing"])
                    .with_label(Label::primary(span.clone(), "it's a trait, which has no fields to give"))
                    .with_hint(msg!["leave out the parentheses: ", code(format!("@{name}"))]);
            }
            ResolveError::AttributeNeeds { name, needs, span } => {
                let mut label = msg!["it needs "];
                label.push(Message::list(needs.iter().map(|n| code(n.clone())), " and "));
                return Diagnostic::error(msg![code(format!("@{name}")), " isn't given what it takes"])
                    .with_label(Label::primary(span.clone(), label))
                    .with_hint(msg!["give it in parentheses: ", code(format!("@{name}({})", needs.join(", ")))]);
            }
            ResolveError::NamedArguments { name, span } => {
                return Diagnostic::error(msg![func(name), " takes its arguments by position"])
                    .with_label(Label::primary(
                        span.clone(),
                        "only a variant's values are given by name",
                    ))
                    .with_hint(msg!["leave out the names: ", code(format!("{name}(…)"))]);
            }
            ResolveError::ConstNotKnown { span } => {
                return Diagnostic::error("a constant's value has to be known while compiling")
                    .with_label(Label::primary(span.clone(), "only known when the program runs"))
                    .with_hint("it's worked out while compiling, before the function runs: its parameters and variables don't have values yet");
            }
            ResolveError::NotBuiltin { span } => {
                return Diagnostic::error(msg![
                    code(som_lang::Builtin::Builtin.name()),
                    " is only for the standard library's functions that the compiler makes"
                ])
                .with_label(Label::primary(span.clone(), "the compiler has nothing to put here"))
                .with_hint("write what the function does");
            }
            ResolveError::TestIsMethod { span } => {
                return Diagnostic::error(msg![code("@test"), " is for a function of its own"])
                    .with_label(Label::primary(span.clone(), "a method"))
                    .with_hint("move it out of the impl block");
            }
            ResolveError::TestCalled {
                name,
                span,
                defined_at,
            } => {
                return Diagnostic::error(msg![
                    func(name),
                    " is a test, run by ",
                    code("som test")
                ])
                .with_label(Label::primary(
                    span.clone(),
                    "only the test runner calls it",
                ))
                .with_label(Label::secondary(
                    defined_at.clone(),
                    msg![code("@test"), " here"],
                ))
                .with_hint(msg![
                    "move what's shared into a ",
                    code("fn"),
                    " without ",
                    code("@test"),
                    ", and call that"
                ]);
            }
            ResolveError::ConstCycle { name, span } => {
                return Diagnostic::error(msg!["constant ", var(name), " is made of itself"])
                    .with_label(Label::primary(span.clone(), "its value comes back to it"));
            }
            ResolveError::NotALoop {
                keyword,
                name,
                span,
                defined_at,
            } => {
                return Diagnostic::error(msg![var(name), " isn't a loop"])
                    .with_label(Label::primary(
                        span.clone(),
                        msg![
                            code(*keyword),
                            " needs the variable of a ",
                            code("for"),
                            " around it"
                        ],
                    ))
                    .with_label(Label::secondary(defined_at.clone(), "defined here"));
            }
        };

        let mut diagnostic = Diagnostic::error(msg!["cannot find ", what, " ", name])
            .with_label(Label::primary(span.clone(), "not found in this scope"));
        if let Some(help) = help {
            diagnostic = diagnostic.with_hint(help.clone());
        }
        for fix in fixes {
            diagnostic = diagnostic.with_fix(fix.clone());
        }
        diagnostic
    }
}

/// How a unit is named in a message: "the standard library", or a package by name.
fn unit_name(unit: &str) -> String {
    match unit {
        som_ast::STD_UNIT => "the standard library".into(),
        "" => "the program".into(),
        package => format!("the package `{package}`"),
    }
}
