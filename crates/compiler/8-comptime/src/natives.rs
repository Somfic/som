//! The C functions done here rather than called: the ones the standard library's text uses,
//! and those that print or read the terminal, which while compiling are the compiler's: what's
//! printed goes to its stderr, and there's nothing to read.

use crate::machine::Machine;
use crate::memory::Byte;
use crate::{ComptimeError, Level, Loc, Said, Stop, Value, count, out_of_bounds, pointer, printf, unsupported};
use som_base::Span;

type Native = fn(&mut Machine<'_, '_>, &[Value], &Span) -> Result<Value, Stop>;

const NATIVES: &[(&str, Native)] = &[
    ("memcpy", copy),
    ("memmove", copy),
    ("memset", set),
    ("memcmp", compare),
    ("strlen", strlen),
    ("snprintf", snprintf),
    ("printf", printf),
    ("puts", puts),
    ("putchar", putchar),
    ("getchar", getchar),
    ("som_compiler_say", say),
];

/// Whether what's printed while compiling is shown: not in an editor, whose stdout and
/// stderr aren't a terminal's, and which works constants out again as each key is typed.
static SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Leaves out what code run while compiling prints, from now on.
pub fn hide_printing() {
    SHOWN.store(false, std::sync::atomic::Ordering::Relaxed);
}

/// `bytes`, printed while compiling: to the compiler's stderr, its stdout being what it makes.
fn print(bytes: &[u8]) {
    use std::io::Write;
    if SHOWN.load(std::sync::atomic::Ordering::Relaxed) {
        let _ = std::io::stderr().write_all(bytes);
    }
}

pub(crate) fn is_native(name: &str) -> bool {
    NATIVES.iter().any(|&(native, _)| native == name)
}

/// Whether C function `name` is done here and changes nothing: not one that prints or
/// reads, which done while compiling is done then and not when the program runs.
pub(crate) fn changes_nothing(name: &str) -> bool {
    is_native(name) && !["printf", "puts", "putchar", "getchar", "som_compiler_say"].contains(&name)
}

impl Machine<'_, '_> {
    /// C function `name`, done here: its result, or `None` if it isn't one of these.
    pub(crate) fn native(
        &mut self,
        name: &str,
        args: &[Value],
        span: &Span,
    ) -> Result<Option<Value>, Stop> {
        match NATIVES.iter().find(|&&(native, _)| native == name) {
            Some((_, run)) => run(self, args, span).map(Some),
            None => Ok(None),
        }
    }
}

/// Where pointer `value` points, which mustn't be null.
fn target(value: &Value, span: &Span) -> Result<Loc, Stop> {
    match pointer(value, span)? {
        Some(loc) => Ok(loc),
        None => out_of_bounds(span),
    }
}

fn copy(m: &mut Machine, args: &[Value], span: &Span) -> Result<Value, Stop> {
    let (dst, src, n) = (
        target(&args[0], span)?,
        target(&args[1], span)?,
        count(&args[2], span)?,
    );
    // All read first: they can overlap.
    let bytes = (0..n)
        .map(|i| m.byte(&src, i, span))
        .collect::<Result<Vec<_>, _>>()?;
    for (i, byte) in bytes.into_iter().enumerate() {
        m.set_byte(&dst, i, byte, span)?;
    }
    Ok(args[0].clone())
}

fn set(m: &mut Machine, args: &[Value], span: &Span) -> Result<Value, Stop> {
    let (dst, n) = (target(&args[0], span)?, count(&args[2], span)?);
    let Value::Int(c) = args[1] else {
        return unsupported("this byte", span);
    };
    for i in 0..n {
        m.set_byte(&dst, i, Byte::Data(c as u8), span)?;
    }
    Ok(args[0].clone())
}

fn compare(m: &mut Machine, args: &[Value], span: &Span) -> Result<Value, Stop> {
    let n = count(&args[2], span)?;
    let a = m.data(&target(&args[0], span)?, n, span)?;
    let b = m.data(&target(&args[1], span)?, n, span)?;
    Ok(Value::Int(a.cmp(&b) as i128))
}

fn strlen(m: &mut Machine, args: &[Value], span: &Span) -> Result<Value, Stop> {
    Ok(Value::Int(
        m.c_text(&target(&args[0], span)?, span)?.len() as i128
    ))
}

/// What `printf`'s `format` and the arguments after it make.
fn formatted(m: &mut Machine, format: &Value, args: &[Value], span: &Span) -> Result<Vec<u8>, Stop> {
    let format = m.c_text(&target(format, span)?, span)?;
    let mut rest = Vec::new();
    for arg in args {
        rest.push(match arg {
            Value::Int(n) => printf::Arg::Int(*n),
            Value::Bool(b) => printf::Arg::Int(*b as i128),
            Value::Float(x) => printf::Arg::Float(*x),
            Value::Ref(loc) => printf::Arg::Text(m.c_text(loc, span)?),
            _ => return unsupported("this argument to `printf`", span),
        });
    }
    match printf::format(&format, &rest) {
        Some(text) => Ok(text),
        None => unsupported("this `printf` format", span),
    }
}

fn printf(m: &mut Machine, args: &[Value], span: &Span) -> Result<Value, Stop> {
    let text = formatted(m, &args[0], &args[1..], span)?;
    print(&text);
    Ok(Value::Int(text.len() as i128))
}

fn puts(m: &mut Machine, args: &[Value], span: &Span) -> Result<Value, Stop> {
    let mut text = m.c_text(&target(&args[0], span)?, span)?;
    text.push(b'\n');
    print(&text);
    Ok(Value::Int(1))
}

fn putchar(_: &mut Machine, args: &[Value], span: &Span) -> Result<Value, Stop> {
    let c = count(&args[0], span)?;
    print(&[c as u8]);
    Ok(Value::Int(c as i128))
}

/// `meta::error("…")`, `warn` and `hint`: kept, to be said where the program calls it.
fn say(m: &mut Machine, args: &[Value], span: &Span) -> Result<Value, Stop> {
    let level = match args[0] {
        Value::Int(0) => Level::Error,
        Value::Int(1) => Level::Warning,
        _ => Level::Hint,
    };
    let message = m.c_text(&target(&args[1], span)?, span)?;
    let trace = m.trace();
    let said = Said {
        level,
        message: String::from_utf8_lossy(&message).into_owned(),
        span: m.blame(span.clone()),
        trace: trace[m.std_frames().min(trace.len())..].to_vec(),
        instance: m.frames.first().and_then(|f| m.mir().inits_in.get(&f.func)).copied(),
        at: None,
    };
    match level {
        Level::Error => {
            let mut said = said;
            if let Some(instance) = said.instance {
                said.trace.extend(m.state.uses.of(m.state.mir, instance));
            }
            m.state.errors.push(ComptimeError::Reported(said));
        }
        _ if m.state.said.contains(&said) => {}
        _ => m.state.said.push(said),
    }
    Ok(Value::Unit)
}

/// The end of the input: while compiling there's none.
fn getchar(_: &mut Machine, _: &[Value], _: &Span) -> Result<Value, Stop> {
    Ok(Value::Int(-1))
}

fn snprintf(m: &mut Machine, args: &[Value], span: &Span) -> Result<Value, Stop> {
    let size = count(&args[1], span)?;
    let text = formatted(m, &args[2], &args[3..], span)?;
    // As much as fits, then the zero byte.
    if size > 0 {
        let dst = target(&args[0], span)?;
        let shown = text.len().min(size - 1);
        for (i, &b) in text[..shown].iter().enumerate() {
            m.set_byte(&dst, i, Byte::Data(b), span)?;
        }
        m.set_byte(&dst, shown, Byte::Data(0), span)?;
    }
    Ok(Value::Int(text.len() as i128))
}
