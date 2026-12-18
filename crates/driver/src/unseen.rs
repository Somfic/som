//! What checking the program for one system doesn't see: the branch of an `@if` it doesn't
//! take. On another system, or with another constant, that branch is the one there, and can
//! read a variable, change it, call a function or name a `use`. So what's said from what's
//! seen ("nothing changes it", "nothing reads it", "it never fails", "this is always true")
//! may not hold there, and its fix would change what the program does or stop it compiling.
//!
//! An `@if` on the system (`@if WINDOWS`) is decided while loading, and the branch it leaves
//! out isn't resolved at all; one on a constant (`@if DEBUG`) is resolved but not checked; one
//! around items leaves its other branch unread. `@if GPU`, `@if PROFILING` and
//! `@if GPU_SUPPORTS_RAY_QUERIES` aren't here: both their branches are checked.
//!
//! Only the words written there are known, so a name written there counts as used.

use std::collections::HashSet;
use std::ops::Range;

use som_ast::{Ast, Id, Span, Stmt};
use som_typeck::Typed;

struct Region {
    file: String,
    range: Range<usize>,
    words: HashSet<String>,
}

pub(crate) struct Unseen {
    regions: Vec<Region>,
}

impl Unseen {
    /// The branches of the program's own code that weren't checked.
    pub(crate) fn new(ast: &Ast, typed: &Typed) -> Self {
        let mut spans: Vec<Span> = (ast.skipped.iter())
            .filter(|s| s.unit == ast.unit)
            .map(|s| s.span.clone())
            .collect();
        for (id, stmt) in ast.stmts.iter() {
            let Stmt::If {
                then, otherwise, ..
            } = stmt
            else {
                continue;
            };
            if id.unit() != ast.unit || !ast.settled.contains(&id) {
                continue;
            }
            let taken = ast.decided.get(&id).copied().or(typed.settled_if(id));
            let left = match taken {
                Some(true) => otherwise.as_deref().unwrap_or_default(),
                Some(false) => &then[..],
                None => continue,
            };
            if let Some(span) = branch_span(ast, left) {
                spans.push(span);
            }
        }
        let regions = (spans.into_iter())
            .map(|span| {
                let range = span.start_offset..span.start_offset + span.length;
                let text = span.source.content();
                let words = (text[range.clone()].split(|c: char| !c.is_alphanumeric() && c != '_'))
                    .filter(|w| !w.is_empty())
                    .map(str::to_string)
                    .collect();
                Region {
                    file: span.source.identifier().to_string(),
                    range,
                    words,
                }
            })
            .collect();
        Unseen { regions }
    }

    fn inside<'a>(&'a self, within: &'a Span) -> impl Iterator<Item = &'a Region> + 'a {
        let (start, end) = (within.start_offset, within.start_offset + within.length);
        (self.regions.iter()).filter(move |r| {
            r.file == within.source.identifier() && start <= r.range.start && r.range.end <= end
        })
    }

    /// Whether code that isn't checked is inside `within`.
    pub(crate) fn any_in(&self, within: &Span) -> bool {
        self.inside(within).next().is_some()
    }

    /// Whether `name` is written in code inside `within` that isn't checked.
    pub(crate) fn names_in(&self, name: &str, within: &Span) -> bool {
        self.inside(within).any(|r| r.words.contains(name))
    }

    /// Whether `name` is written in code that isn't checked, in file `file`.
    pub(crate) fn names_in_file(&self, name: &str, file: &str) -> bool {
        (self.regions.iter()).any(|r| r.file == file && r.words.contains(name))
    }

    /// Whether `name` is written anywhere in the program's code that isn't checked.
    pub(crate) fn names(&self, name: &str) -> bool {
        self.regions.iter().any(|r| r.words.contains(name))
    }
}

/// From the first statement of `stmts` to the end of the last.
fn branch_span(ast: &Ast, stmts: &[Id<Stmt>]) -> Option<Span> {
    let (first, last) = (
        ast.stmts.span(*stmts.first()?),
        ast.stmts.span(*stmts.last()?),
    );
    let end = last.start_offset + last.length;
    (first.source.identifier() == last.source.identifier() && first.start_offset <= end)
        .then(|| Span::from_range(first.start_offset..end, first.source.clone()))
}

/// The span of the innermost function of the program's own that `at` is in: what a local
/// variable or parameter is seen in.
pub(crate) fn function_around(ast: &Ast, at: &Span) -> Option<Span> {
    (ast.funcs.iter())
        .filter(|&(f, _)| f.unit() == ast.unit)
        .map(|(f, _)| ast.funcs.span(f))
        .filter(|f| {
            f.source.identifier() == at.source.identifier()
                && f.start_offset <= at.start_offset
                && at.start_offset < f.start_offset + f.length
        })
        .min_by_key(|f| f.length)
        .cloned()
}
