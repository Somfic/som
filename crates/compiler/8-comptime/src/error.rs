use crate::limits::{DEPTH_LIMIT, STEP_LIMIT};
use som_base::message::code;
use som_mir::FuncId;
use som_base::{Diagnostic, Fix, Label, Span, msg};

/// One step of the code running while compiling, from the innermost out: a call, at `span`,
/// working out `name`; then the `@const` being worked out, at its declaration; last, where the generic
/// function it's in is used.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Working {
    pub name: String,
    pub span: Span,
    pub step: Step,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Step {
    /// A call of function `name`.
    Call,
    /// The constant `name`.
    Constant,
    /// A use of the generic function `name`, `size<9>`, for which it's worked out.
    Instance,
}

/// What code running while compiling has the compiler say: `@meta::warn("…")`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Said {
    pub level: Level,
    pub message: String,
    pub span: Span,
    pub trace: Vec<Working>,
    /// The generic function's instance it's in, if it is in one.
    pub instance: Option<FuncId>,
    /// Where to point instead of `span`: see [`ComptimeError::point_into`].
    pub at: Option<Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Level {
    Error,
    Warning,
    Hint,
}

impl Said {
    /// Points at the innermost place that's `own`, the program's rather than a package's: `false` if
    /// there's none.
    pub fn point_into(&mut self, own: impl Fn(&Span) -> bool) -> bool {
        let found = innermost(&self.span, &self.trace, own);
        self.at = found.clone().filter(|at| *at != self.span);
        found.is_some()
    }

    /// What to order several by: where each points, and for one said of several uses of what it's in,
    /// theirs.
    pub fn place(&self) -> Vec<(String, usize)> {
        let at = self.at.as_ref().unwrap_or(&self.span);
        std::iter::once(at)
            .chain(self.trace.iter().map(|w| &w.span))
            .map(|span| (span.source.identifier().to_string(), span.start_offset))
            .collect()
    }

    pub fn to_diagnostic(&self) -> Diagnostic {
        let message = self.message.as_str();
        let d = match self.level {
            Level::Error => Diagnostic::error(message),
            Level::Warning => Diagnostic::warning(message),
            Level::Hint => Diagnostic::hint(message),
        };
        let d = d.with_label(Label::primary(self.span.clone(), "said here, while compiling"));
        point_at(with_trace(d, &self.span, &self.trace, true), self.at.as_ref())
    }
}

fn innermost(span: &Span, trace: &[Working], own: impl Fn(&Span) -> bool) -> Option<Span> {
    std::iter::once(span).chain(trace.iter().map(|w| &w.span)).find(|s| own(s)).cloned()
}

/// `d` with its label at `at` as the one it's about, and first.
fn point_at(mut d: Diagnostic, at: Option<&Span>) -> Diagnostic {
    if let Some(at) = at
        && let Some(i) = d.labels.iter().position(|l| l.span == *at)
    {
        for (k, label) in d.labels.iter_mut().enumerate() {
            label.is_primary = k == i;
        }
        let label = d.labels.remove(i);
        d.labels.insert(0, label);
    }
    d
}

/// Why a `@const`'s value couldn't be worked out. `span` is where running stopped; `trace`
/// is how it got there.
#[derive(Debug, PartialEq, Eq)]
pub enum ComptimeError {
    ConstCallsExtern {
        function: String,
        /// Why it can't be: it only exists when the program runs, or its library can't be
        /// loaded.
        reason: String,
        span: Span,
        trace: Vec<Working>,
    },
    ConstReachedImpossible {
        span: Span,
        trace: Vec<Working>,
    },
    /// It divided by zero, or, with `overflow`, worked out `MIN / -1`.
    ConstDividedByZero {
        overflow: bool,
        span: Span,
        trace: Vec<Working>,
    },
    /// A plain `+`, `-` or `*` went past an end of its type.
    ConstOverflowed {
        op: &'static str,
        ty: String,
        span: Span,
        trace: Vec<Working>,
    },
    /// It ran for longer than `STEP_LIMIT` steps: most likely, it never ends.
    ConstTooLong {
        span: Span,
        trace: Vec<Working>,
    },
    /// It called a C function that ends the program, `exit(3)`: while compiling there's no
    /// program to end.
    ConstExited {
        function: String,
        code: Option<i64>,
        span: Span,
        trace: Vec<Working>,
    },
    /// Its calls went deeper than `DEPTH_LIMIT`: most likely, a recursion that never ends.
    ConstTooDeep {
        span: Span,
        trace: Vec<Working>,
    },
    /// It would have more than `limit` bytes allocated at once.
    ConstTooMuchMemory {
        limit: usize,
        span: Span,
        trace: Vec<Working>,
    },
    ConstCycle {
        name: String,
        span: Span,
        trace: Vec<Working>,
    },
    /// It read or wrote memory it doesn't have: freed, past its end, or through a null
    /// pointer. Only unchecked pointer code can.
    ConstOutOfBounds {
        span: Span,
        trace: Vec<Working>,
    },
    /// It reached `panic(message)`: a check that didn't hold, like `assert`'s.
    ConstFailed {
        message: String,
        span: Span,
        trace: Vec<Working>,
        /// Where to point instead of `span`: see [`ComptimeError::point_into`].
        at: Option<Span>,
    },
    /// `@meta::error("…")`.
    Reported(Said),
    ConstNotSupported {
        what: &'static str,
        span: Span,
        trace: Vec<Working>,
    },
    /// Its value can't be put in the program: it holds memory, or is a kind of value that
    /// can't be kept yet.
    ConstHoldsMemory {
        name: String,
        /// The part of it that can't be: `NUMBERS.mem.ptr`. `None` for all of it.
        part: Option<String>,
        what: &'static str,
        span: Span,
    },
    /// A shader asked for (`gpu::fragment(f)`, …) that can't be compiled for the GPU.
    Shader(som_shader::ShaderError),
}

impl ComptimeError {
    /// What a check says, `@panic("…")` or `@meta::error("…")`, points at the innermost place that's
    /// `own`, the program's: one in a package is about the code using it.
    pub fn point_into(&mut self, own: impl Fn(&Span) -> bool) {
        match self {
            ComptimeError::Reported(said) => {
                said.point_into(own);
            }
            ComptimeError::ConstFailed { span, trace, at, .. } => {
                *at = innermost(span, trace, own).filter(|at| at != span);
            }
            _ => {}
        }
    }

    pub fn to_diagnostic(&self) -> Diagnostic {
        let (d, span, label, trace) = match self {
            ComptimeError::Reported(said) => return said.to_diagnostic(),
            ComptimeError::Shader(e) => return e.to_diagnostic(),
            ComptimeError::ConstCallsExtern {
                function,
                reason,
                span,
                trace,
            } => (
                Diagnostic::error(msg![
                    "a constant can't call ",
                    code(function),
                    " while compiling"
                ])
                .with_hint(reason.clone()),
                span,
                msg!["calls ", code(function)],
                trace,
            ),
            ComptimeError::ConstReachedImpossible { span, trace } => (
                Diagnostic::error(msg!["this constant reached ", code("@impossible")]),
                span,
                msg!["reached here"],
                trace,
            ),
            ComptimeError::ConstDividedByZero {
                overflow: false,
                span,
                trace,
            } => (
                Diagnostic::error("this constant divides by zero"),
                span,
                msg!["divides by zero here"],
                trace,
            ),
            ComptimeError::ConstDividedByZero {
                overflow: true,
                span,
                trace,
            } => (
                Diagnostic::error("this constant divides the smallest number by -1")
                    .with_hint("its result is one too big for its type"),
                span,
                msg!["divides here"],
                trace,
            ),
            ComptimeError::ConstOverflowed { op, ty, span, trace } => {
                let article = if ty.starts_with('i') { "an" } else { "a" };
                let mut d = Diagnostic::error(msg![
                    "this constant's ",
                    code(*op),
                    " goes past what ",
                    article,
                    " ",
                    code(ty.clone()),
                    " holds"
                ])
                .with_hint(msg![
                    "where that's meant, ",
                    code(format!("{op}%")),
                    " wraps round and ",
                    code(format!("{op}|")),
                    " stays at the end"
                ]);
                if let Some(at) = operator_at(span, op) {
                    for (suffix, does) in [("%", "wrap round"), ("|", "stay at the end")] {
                        let to = format!("{op}{suffix}");
                        let title = msg!["change to ", code(to.clone()), ", to ", does];
                        d = d.with_fix(Fix::replace(title, at.clone(), to));
                    }
                }
                (d, span, msg!["goes past here"], trace)
            }
            ComptimeError::ConstTooLong { span, trace } => (
                Diagnostic::error("this constant takes too long to work out").with_hint(format!(
                    "it ran {STEP_LIMIT} steps without finishing: it may never end"
                )),
                span,
                msg!["still running here"],
                trace,
            ),
            ComptimeError::ConstExited {
                function,
                code: exit_code,
                span,
                trace,
            } => (
                Diagnostic::error(match exit_code {
                    Some(n) => msg!["this constant ends the program, with ", code(format!("{function}({n})"))],
                    None => msg!["this constant ends the program, with ", code(function)],
                })
                .with_hint(msg![
                    "while compiling there's no program to end: call it without ",
                    code("@"),
                    " to have it happen when the program runs"
                ]),
                span,
                msg!["ends here"],
                trace,
            ),
            ComptimeError::ConstTooDeep { span, trace } => (
                Diagnostic::error("this constant's calls go too deep").with_hint(format!(
                    "calls went {DEPTH_LIMIT} deep without returning: a recursion may never end"
                )),
                span,
                msg!["still calling here"],
                trace,
            ),
            ComptimeError::ConstTooMuchMemory { limit, span, trace } => (
                Diagnostic::error("this constant needs too much memory").with_hint(format!(
                    "code run while compiling may have {} MB allocated at once",
                    limit >> 20
                )),
                span,
                msg!["allocates here"],
                trace,
            ),
            ComptimeError::ConstCycle { name, span, trace } => (
                Diagnostic::error(msg!["constant ", code(name), " is made of itself"]),
                span,
                msg!["needs ", code(name), " to work out ", code(name)],
                trace,
            ),
            ComptimeError::ConstOutOfBounds { span, trace } => (
                Diagnostic::error("this constant uses memory it doesn't have")
                    .with_hint("memory that's freed, past the end of its allocation, or null"),
                span,
                msg!["used here"],
                trace,
            ),
            ComptimeError::ConstFailed {
                message,
                span,
                trace,
                ..
            } => (
                Diagnostic::error(message.as_str()),
                span,
                msg!["failed here, while compiling"],
                trace,
            ),
            ComptimeError::ConstNotSupported { what, span, trace } => (
                Diagnostic::error(msg!["a constant can't use ", *what, " yet"]),
                span,
                msg!["used here, while compiling"],
                trace,
            ),
            ComptimeError::ConstHoldsMemory {
                name,
                part,
                what,
                span,
            } => {
                let label = match part {
                    Some(part) => msg![code(part), " is ", *what],
                    None => msg!["its value is ", *what],
                };
                return Diagnostic::error(msg![
                    "constant ",
                    code(name),
                    " can't be put in the program"
                ])
                .with_label(Label::primary(span.clone(), label))
                .with_hint(
                    "a constant's value can be numbers, bools, text, and structs, enums, \
                     arrays and optionals of those",
                );
            }
        };
        let d = d.with_label(Label::primary(span.clone(), label));
        let d = with_trace(d, span, trace, !matches!(self, ComptimeError::ConstTooDeep { .. }));
        match self {
            ComptimeError::ConstFailed { at, .. } => point_at(d, at.as_ref()),
            _ => d,
        }
    }
}

/// `d`, of what's at `span`, with how running got there, and with `depth`, how deep it was if not
/// each call is shown.
fn with_trace(mut d: Diagnostic, span: &Span, trace: &[Working], depth: bool) -> Diagnostic {
    // Each place once: recursion calls from the same few places, many times over.
    let mut shown: Vec<&Working> = Vec::new();
    for working in trace {
        // Where it stopped is labelled already.
        if working.span == *span {
            continue;
        }
        if !shown.iter().any(|w| w.span == working.span && w.step == working.step) {
            shown.push(working);
        }
    }
    for working in &shown {
        let label = match working.step {
            Step::Call => msg![code(format!("{}(…)", working.name)), " is called here"],
            Step::Constant => msg!["while working out ", code(&working.name)],
            Step::Instance => msg![code(&working.name), " is used here"],
        };
        d = d.with_label(Label::secondary(working.span.clone(), label));
    }
    let is_call = |w: &&Working| w.step == Step::Call;
    let calls = trace.iter().filter(is_call).count();
    let shown_calls = shown.iter().filter(|w| is_call(w)).count();
    if depth && calls > shown_calls {
        d = d.with_hint(format!("it was {calls} calls deep"));
    }
    d
}

/// Where `op` is in `lhs op rhs` at `span`: the last one outside brackets and quotes, with
/// something it's worked out of before it, so not a `-` that negates.
fn operator_at(span: &Span, op: &str) -> Option<Span> {
    let text = span.get_text();
    let bytes = text.as_bytes();
    let (mut depth, mut quote, mut found) = (0usize, None, None);
    let mut last = None;
    for (i, &byte) in bytes.iter().enumerate() {
        match (quote, byte) {
            (Some(q), b) if b == q && bytes.get(i.wrapping_sub(1)) != Some(&b'\\') => quote = None,
            (Some(_), _) => continue,
            (None, b'"' | b'\'') => quote = Some(byte),
            (None, b'(' | b'[' | b'{') => depth += 1,
            (None, b')' | b']' | b'}') => depth = depth.saturating_sub(1),
            (None, _) if depth == 0 && text[i..].starts_with(op) => {
                let after = bytes.get(i + op.len());
                let operand_before = last.is_some_and(|b: u8| b.is_ascii_alphanumeric() || b"_)]}\"'".contains(&b));
                if operand_before && !matches!(after, Some(b'%' | b'|' | b'*')) {
                    found = Some(i);
                }
            }
            _ => {}
        }
        if quote.is_none() && !byte.is_ascii_whitespace() {
            last = Some(byte);
        }
    }
    let start = span.start_offset + found?;
    Some(Span::from_range(start..start + op.len(), span.source.clone()))
}
