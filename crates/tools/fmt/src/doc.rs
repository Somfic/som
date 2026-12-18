//! What's laid out, and how: Wadler's pretty printer, as Prettier has it. A group goes on one
//! line if it fits, up to the next line break that's sure to come; if not, its lines break.

#[derive(Clone, Debug)]
pub(crate) enum Doc {
    Text(String),
    /// A space on one line; a new line if its group breaks.
    Line,
    /// Nothing on one line; a new line if its group breaks.
    SoftLine,
    /// Always a new line; `blank` leaves an empty one before it.
    HardLine { blank: bool },
    /// Only on one line: `,` between items, left out when each has a line of its own.
    IfFlat(String),
    /// Indented, by one level, where its group breaks: a group on one line doesn't indent
    /// a block it ends with, `f(a, (p) => {`.
    Indent(Vec<Doc>),
    /// `block`: a block's, which breaks inside the line around it rather than that line
    /// breaking, `f(a, (p) => {`, if it doesn't fit. `whole`: on one line only if all of it
    /// fits, each of its lines broken if not, and to the line around it, one line.
    Group { docs: Vec<Doc>, broken: bool, block: bool, whole: bool },
    Concat(Vec<Doc>),
}

impl Doc {
    pub fn text(s: impl Into<String>) -> Doc {
        Doc::Text(s.into())
    }

    pub fn group(docs: Vec<Doc>) -> Doc {
        Doc::Group { docs, broken: false, block: false, whole: false }
    }

    pub fn block(docs: Vec<Doc>) -> Doc {
        Doc::Group { docs, broken: false, block: true, whole: false }
    }

    pub fn broken(docs: Vec<Doc>) -> Doc {
        Doc::Group { docs, broken: true, block: true, whole: false }
    }

    pub fn whole(docs: Vec<Doc>) -> Doc {
        Doc::Group { docs, broken: false, block: false, whole: true }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Flat,
    Break,
}

pub(crate) fn print(doc: &Doc, width: usize, indent: usize) -> String {
    let mut out = String::new();
    let mut column = 0;
    let mut stack: Vec<(usize, Mode, &Doc)> = vec![(0, Mode::Break, doc)];
    while let Some((at, mode, doc)) = stack.pop() {
        match doc {
            Doc::Text(s) => {
                out.push_str(s);
                column = match s.rfind('\n') {
                    Some(i) => s[i + 1..].chars().count(),
                    None => column + s.chars().count(),
                };
            }
            Doc::IfFlat(s) => {
                if mode == Mode::Flat {
                    out.push_str(s);
                    column += s.chars().count();
                }
            }
            Doc::Line | Doc::SoftLine if mode == Mode::Flat => {
                if matches!(doc, Doc::Line) {
                    out.push(' ');
                    column += 1;
                }
            }
            Doc::Line | Doc::SoftLine | Doc::HardLine { blank: false } => {
                newline(&mut out, at, false);
                column = at;
            }
            Doc::HardLine { blank: true } => {
                newline(&mut out, at, true);
                column = at;
            }
            Doc::Indent(docs) => {
                let at = if mode == Mode::Break { at + indent } else { at };
                stack.extend(docs.iter().rev().map(|d| (at, mode, d)));
            }
            Doc::Concat(docs) => stack.extend(docs.iter().rev().map(|d| (at, mode, d))),
            Doc::Group { docs, broken, block, whole } => {
                let room = width.saturating_sub(column);
                // A block on one line is all on it: breaking at a `{` inside is for what's
                // around a block, `f(a, (p) => {`.
                let whole = !(*block || *whole) || flat_width(docs).is_some_and(|w| w <= room);
                let flat = !broken && whole && fits(room, docs, &stack);
                let mode = if flat { Mode::Flat } else { Mode::Break };
                stack.extend(docs.iter().rev().map(|d| (at, mode, d)));
            }
        }
    }
    out
}

fn newline(out: &mut String, at: usize, blank: bool) {
    while out.ends_with(' ') {
        out.pop();
    }
    out.push('\n');
    if blank {
        out.push('\n');
    }
    out.extend(std::iter::repeat_n(' ', at));
}

/// Whether `docs` fit in `room` on one line, with what comes after them up to the next line
/// break that comes either way.
fn fits(room: usize, docs: &[Doc], rest: &[(usize, Mode, &Doc)]) -> bool {
    let mut room = room as isize;
    let mut work: Vec<(Mode, &Doc)> = docs.iter().rev().map(|d| (Mode::Flat, d)).collect();
    let mut rest = rest.iter().rev();
    loop {
        let Some((mode, doc)) = work.pop() else {
            match rest.next() {
                Some(&(_, mode, doc)) => {
                    work.push((mode, doc));
                    continue;
                }
                None => return true,
            }
        };
        match doc {
            Doc::Text(s) => match s.find('\n') {
                Some(i) => return room >= s[..i].chars().count() as isize,
                None => room -= s.chars().count() as isize,
            },
            Doc::IfFlat(s) if mode == Mode::Flat => room -= s.chars().count() as isize,
            Doc::IfFlat(_) => {}
            Doc::Line if mode == Mode::Flat => room -= 1,
            Doc::SoftLine if mode == Mode::Flat => {}
            Doc::Line | Doc::SoftLine | Doc::HardLine { .. } => return room >= 0,
            Doc::Indent(docs) | Doc::Concat(docs) => {
                work.extend(docs.iter().rev().map(|d| (mode, d)));
            }
            Doc::Group { docs, broken, block, .. } => {
                let mode = match (*broken, *block, mode) {
                    (true, ..) => Mode::Break,
                    // All of it, if it fits; if not, up to its first break.
                    (false, true, Mode::Flat) => match flat_width(docs) {
                        Some(w) if w as isize <= room => Mode::Flat,
                        _ => Mode::Break,
                    },
                    _ => mode,
                };
                work.extend(docs.iter().rev().map(|d| (mode, d)));
            }
        }
        if room < 0 {
            return false;
        }
    }
}

/// How wide `docs` are on one line, if they can be.
fn flat_width(docs: &[Doc]) -> Option<usize> {
    let mut width = 0;
    for doc in docs {
        width += match doc {
            Doc::Text(s) if s.contains('\n') => return None,
            Doc::Text(s) | Doc::IfFlat(s) => s.chars().count(),
            Doc::Line => 1,
            Doc::SoftLine => 0,
            Doc::HardLine { .. } | Doc::Group { broken: true, .. } => return None,
            Doc::Indent(docs) | Doc::Concat(docs) | Doc::Group { docs, .. } => flat_width(docs)?,
        };
    }
    Some(width)
}
