//! The file as a tree of what's in brackets, laid out as `Doc`s. A block's statements keep
//! the lines they're on, as new lines end them; a list's items, an expression's operands and
//! a block written on one line go on one line if it fits, and break if not.

use std::collections::HashMap;

use som_lexer::TokenKind;

use crate::doc::Doc;
use crate::tokens::{Role, Tok, space};

/// What's in a pair of brackets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Paren,
    Bracket,
    /// A struct written out, `P { x: 1 }`, or matched, `P { x, .. }`.
    List,
    /// A struct's or enum's fields or variants, where they're declared: one a line, as
    /// written, if they were on more than one.
    Fields,
    /// Statements or items: each a line of its own, as written.
    Block,
    /// A `match`'s arms: as a block's statements, but a `,` separates them too.
    Arms,
}

/// What can't be laid out: a comment in the middle of an expression.
#[derive(Debug)]
pub(crate) struct Unsupported;

enum Node {
    Tok(usize),
    Group(Group),
}

struct Group {
    kind: Kind,
    open: usize,
    close: usize,
    children: Vec<Node>,
}

/// A statement, an item or one of a list's: the nodes it's made of, whether an empty line came
/// before it, and the comment at the end of its line.
#[derive(Default)]
struct Entry {
    nodes: Vec<Node>,
    blank: bool,
    trailing: Option<usize>,
}

pub(crate) struct Layout<'a> {
    toks: &'a [Tok],
    /// By where the `{` is in the file: what it holds, if it isn't a block.
    braces: &'a HashMap<usize, Kind>,
    /// Laying out an operand after an operator, `+ (b + c)`: its brackets don't hold the line
    /// around them, which breaks at the operators first.
    later_operand: std::cell::Cell<bool>,
}

impl<'a> Layout<'a> {
    pub fn new(toks: &'a [Tok], braces: &'a HashMap<usize, Kind>) -> Self {
        Layout {
            toks,
            braces,
            later_operand: std::cell::Cell::new(false),
        }
    }

    pub fn file(&self) -> Result<Doc, Unsupported> {
        let nodes = self.tree()?;
        let entries = self.entries(nodes, false)?;
        let mut docs = Vec::new();
        for (i, entry) in entries.iter().enumerate() {
            if i > 0 {
                docs.push(Doc::HardLine { blank: entry.blank });
            }
            docs.push(self.entry(entry));
        }
        docs.push(Doc::HardLine { blank: false });
        Ok(Doc::Concat(docs))
    }

    fn tree(&self) -> Result<Vec<Node>, Unsupported> {
        let mut stack: Vec<(usize, Vec<Node>)> = Vec::new();
        let mut top = Vec::new();
        for (i, tok) in self.toks.iter().enumerate() {
            match tok.kind {
                TokenKind::OpenParen | TokenKind::OpenBracket | TokenKind::OpenBrace => {
                    stack.push((i, std::mem::take(&mut top)));
                }
                TokenKind::CloseParen | TokenKind::CloseBracket | TokenKind::CloseBrace => {
                    let (open, outer) = stack.pop().ok_or(Unsupported)?;
                    let kind = match self.toks[open].kind {
                        TokenKind::OpenParen => Kind::Paren,
                        TokenKind::OpenBracket => Kind::Bracket,
                        _ => (self.braces.get(&self.toks[open].start).copied())
                            .unwrap_or(Kind::Block),
                    };
                    let children = std::mem::replace(&mut top, outer);
                    top.push(Node::Group(Group {
                        kind,
                        open,
                        close: i,
                        children,
                    }));
                }
                _ => top.push(Node::Tok(i)),
            }
        }
        match stack.is_empty() {
            true => Ok(top),
            false => Err(Unsupported),
        }
    }

    fn first(&self, node: &Node) -> usize {
        match node {
            Node::Tok(i) => *i,
            Node::Group(g) => g.open,
        }
    }

    fn last(&self, node: &Node) -> usize {
        match node {
            Node::Tok(i) => *i,
            Node::Group(g) => g.close,
        }
    }

    /// `nodes` split where a new line starts a statement or an item, or at a `,` with `commas`
    /// and a `;` without, with the comments on lines of their own as entries of their own.
    fn entries(&self, nodes: Vec<Node>, commas: bool) -> Result<Vec<Entry>, Unsupported> {
        let mut entries: Vec<Entry> = Vec::new();
        let mut current = Entry::default();
        // Inside `<…>`, `Map<u64, V>`, a `,` and a new line separate type arguments.
        let mut generic = 0usize;
        let mut nodes = nodes.into_iter().peekable();
        while let Some(node) = nodes.next() {
            let first = self.first(&node);
            let tok = &self.toks[first];
            let inside = generic > 0;
            match tok.role {
                Role::GenericOpen => generic += 1,
                Role::GenericClose => generic = generic.saturating_sub(1),
                _ => {}
            }
            if inside {
                current.nodes.push(node);
                continue;
            }
            // Not the `;` in `if a f = 4; else f = 5`, which the `else` goes on from.
            let goes_on = (nodes.peek()).is_some_and(|n| self.toks[self.first(n)].continues_line());
            let separates = match tok.kind {
                TokenKind::Comma => commas,
                TokenKind::Semicolon => !commas && !goes_on,
                _ => false,
            };
            if matches!(node, Node::Tok(_)) && separates {
                if !current.nodes.is_empty() {
                    entries.push(std::mem::take(&mut current));
                }
                continue;
            }
            if tok.is_comment() {
                let owner = match current.nodes.is_empty() {
                    false => Some(&mut current),
                    true => entries.last_mut().filter(|e| !e.nodes.is_empty()),
                };
                match owner {
                    // At the end of the line of what's before it.
                    Some(owner) if tok.newlines == 0 && owner.trailing.is_none() => {
                        owner.trailing = Some(first);
                    }
                    Some(_) if tok.newlines == 0 => return Err(Unsupported),
                    _ => {
                        if !current.nodes.is_empty() {
                            entries.push(std::mem::take(&mut current));
                        }
                        entries.push(Entry {
                            nodes: vec![node],
                            blank: tok.newlines >= 2,
                            trailing: None,
                        });
                    }
                }
                continue;
            }
            let starts = tok.newlines > 0 && !tok.continues_line();
            if starts && !current.nodes.is_empty() {
                entries.push(std::mem::take(&mut current));
            }
            // A comment at the end of the line before, with this going on from that line.
            if current.trailing.is_some() {
                return Err(Unsupported);
            }
            if current.nodes.is_empty() {
                current.blank = tok.newlines >= 2;
            }
            current.nodes.push(node);
        }
        if !current.nodes.is_empty() {
            entries.push(current);
        }
        Ok(entries)
    }

    fn entry(&self, entry: &Entry) -> Doc {
        let mut docs = vec![self.sequence(&entry.nodes)];
        if let Some(comment) = entry.trailing {
            docs.push(Doc::text(format!(" {}", self.toks[comment].text)));
        }
        Doc::Concat(docs)
    }

    fn has_comments(&self, entries: &[Entry]) -> bool {
        (entries.iter()).any(|e| {
            e.trailing.is_some()
                || matches!(e.nodes.first(), Some(Node::Tok(i)) if self.toks[*i].is_comment())
        })
    }

    fn group(&self, g: &Group) -> Doc {
        // What's inside is laid out on its own: an operand there is first again.
        let later = self.later_operand.replace(false);
        let doc = self.group_of(g, later);
        self.later_operand.set(later);
        doc
    }

    fn group_of(&self, g: &Group, later: bool) -> Doc {
        let (open, close) = (&self.toks[g.open], &self.toks[g.close]);
        let entries = match self.entries_of(g) {
            Some(entries) => entries,
            None => return self.as_written(g),
        };
        if entries.is_empty() {
            return Doc::text(format!("{}{}", open.text, close.text));
        }
        let spread = open.line != close.line;
        let comments = self.has_comments(&entries);
        let (pad, broken) = match g.kind {
            Kind::Paren | Kind::Bracket => (Doc::SoftLine, comments),
            Kind::List => (Doc::Line, comments),
            Kind::Fields | Kind::Block | Kind::Arms => (Doc::Line, comments || spread),
        };
        let mut inner = vec![pad.clone()];
        for (i, entry) in entries.iter().enumerate() {
            if i > 0 {
                inner.push(match g.kind {
                    Kind::Block => Doc::IfFlat(";".into()),
                    _ => Doc::IfFlat(",".into()),
                });
                inner.push(match broken && entry.blank {
                    true => Doc::HardLine { blank: true },
                    false => Doc::Line,
                });
            }
            inner.push(self.entry(entry));
        }
        let docs = vec![
            Doc::text(&open.text),
            Doc::Indent(inner),
            pad,
            Doc::text(&close.text),
        ];
        match broken {
            true => Doc::broken(docs),
            false if matches!(g.kind, Kind::Block | Kind::Arms) => Doc::block(docs),
            // `(a + b) * c`, grouped, breaks inside as a block does, to end `) * c`.
            false if g.kind == Kind::Paren
                && entries.len() == 1
                && !self.called(g)
                && !later =>
            {
                Doc::block(docs)
            }
            // `P { a, b, c }`, `[a, b, c]` or `f(a, b, c)`: all on one line, or each on a line
            // of its own, not broken inside one of them, and the line around it breaks first.
            // Unless the last ends with a block, as a closure does, `f(a, b, (p) => {`, which
            // breaks inside.
            false if (matches!(g.kind, Kind::List | Kind::Bracket)
                || (g.kind == Kind::Paren && self.called(g)))
                && entries.len() > 2
                && !self.ends_with_block(&entries) =>
            {
                Doc::whole(docs)
            }
            false => Doc::group(docs),
        }
    }

    /// Whether the last of `entries` ends with a block: `(p) => { … }`, or an `if`'s.
    fn ends_with_block(&self, entries: &[Entry]) -> bool {
        (entries.last().and_then(|e| e.nodes.last()))
            .is_some_and(|n| matches!(n, Node::Group(g) if matches!(g.kind, Kind::Block | Kind::Arms)))
    }

    /// Whether `(` opens a call's arguments, `f(`, rather than grouping: right after a value.
    fn called(&self, g: &Group) -> bool {
        let open = &self.toks[g.open];
        g.open > 0 && !open.spaced && {
            let before = &self.toks[g.open - 1];
            before.kind.ends_value() || before.role == Role::GenericClose
        }
    }

    fn entries_of(&self, g: &Group) -> Option<Vec<Entry>> {
        let children = g.children.iter().map(|n| self.copy(n)).collect();
        self.entries(children, g.kind != Kind::Block).ok()
    }

    /// A group whose comments can't be placed: on one line with what's around it, as best
    /// it can, which the check after rejects if that changes it.
    fn as_written(&self, g: &Group) -> Doc {
        let mut docs = vec![Doc::text(&self.toks[g.open].text)];
        let mut prev = g.open;
        for node in &g.children {
            if space(&self.toks[prev], &self.toks[self.first(node)]) {
                docs.push(Doc::text(" "));
            }
            docs.push(self.node(node));
            prev = self.last(node);
        }
        docs.push(Doc::text(&self.toks[g.close].text));
        Doc::Concat(docs)
    }

    fn copy(&self, node: &Node) -> Node {
        match node {
            Node::Tok(i) => Node::Tok(*i),
            Node::Group(g) => Node::Group(Group {
                kind: g.kind,
                open: g.open,
                close: g.close,
                children: g.children.iter().map(|n| self.copy(n)).collect(),
            }),
        }
    }

    fn node(&self, node: &Node) -> Doc {
        match node {
            Node::Tok(i) => Doc::text(&self.toks[*i].text),
            Node::Group(g) => self.group(g),
        }
    }

    /// A statement or an item: its operators broken at up to its first block, `if a && b {`,
    /// and what follows that as it comes.
    fn sequence(&self, nodes: &[Node]) -> Doc {
        let block = (nodes.iter())
            .position(|n| matches!(n, Node::Group(g) if matches!(g.kind, Kind::Block | Kind::Arms)))
            .unwrap_or(nodes.len());
        let (head, tail) = nodes.split_at(block);
        let mut docs = vec![self.head(head, tail.is_empty())];
        let mut prev = head.last().map(|n| self.last(n));
        for node in tail {
            if let Some(p) = prev
                && space(&self.toks[p], &self.toks[self.first(node)])
            {
                docs.push(Doc::text(" "));
            }
            docs.push(self.node(node));
            prev = Some(self.last(node));
        }
        Doc::Concat(docs)
    }

    /// What's before the first block. With a `where`, `impl Hash for Stack where T is Hash`, that goes on a line of
    /// its own if it doesn't fit, indented, and so does the `= value` of a function that's all there is, `ends`.
    fn head(&self, nodes: &[Node], ends: bool) -> Doc {
        let tok = |k: usize| match nodes.get(k) {
            Some(Node::Tok(i)) => Some(&self.toks[*i]),
            _ => None,
        };
        let Some(at) = (1..nodes.len()).find(|&k| tok(k).is_some_and(|t| t.starts_where) && tok(k + 1).is_some()) else {
            return self.operands(nodes);
        };
        let mut generic = 0usize;
        let mut commas = Vec::new();
        let mut value = nodes.len();
        for k in at + 1..nodes.len() {
            let Some(tok) = tok(k) else { continue };
            match (tok.role, tok.kind) {
                (Role::GenericOpen, _) => generic += 1,
                (Role::GenericClose, _) => generic = generic.saturating_sub(1),
                (_, TokenKind::Comma) if generic == 0 => commas.push(k),
                (_, TokenKind::Equals) if generic == 0 => {
                    value = k;
                    break;
                }
                _ => {}
            }
        }
        // `T is Hash, N: usize`: each on a line of its own if they don't fit on one.
        let mut said = vec![self.spaced(&nodes[at..commas.first().copied().unwrap_or(value)])];
        let mut more = Vec::new();
        for (n, &comma) in commas.iter().enumerate() {
            let end = commas.get(n + 1).copied().unwrap_or(value);
            if comma + 1 < end {
                more.extend([Doc::text(","), Doc::Line, self.spaced(&nodes[comma + 1..end])]);
            }
        }
        said.push(Doc::Indent(more));
        let mut rest = vec![Doc::Line, Doc::group(said)];
        if value < nodes.len() {
            rest.push(if ends { Doc::Line } else { Doc::text(" ") });
            rest.push(self.operands(&nodes[value..]));
        }
        Doc::group(vec![self.operands(&nodes[..at]), Doc::Indent(rest)])
    }

    /// `nodes` broken before the loosest operators between them, if they don't fit: `a + b *
    /// c` before the `+`, each operand on a line of its own, indented.
    fn operands(&self, nodes: &[Node]) -> Doc {
        let mut generic = 0usize;
        let mut ops: Vec<(usize, u8)> = Vec::new();
        for (k, node) in nodes.iter().enumerate() {
            let Node::Tok(i) = node else { continue };
            match self.toks[*i].role {
                Role::GenericOpen => generic += 1,
                Role::GenericClose => generic = generic.saturating_sub(1),
                Role::Binary(p) if p >= 1 && generic == 0 && k > 0 && k + 1 < nodes.len() => {
                    ops.push((k, p));
                }
                _ => {}
            }
        }
        let Some(loosest) = ops.iter().map(|&(_, p)| p).min() else {
            return self.chained(nodes);
        };
        let cuts: Vec<usize> = (ops.iter())
            .filter(|&&(_, p)| p == loosest)
            .map(|&(k, _)| k)
            .collect();
        let mut rest = Vec::new();
        for (n, &cut) in cuts.iter().enumerate() {
            let end = cuts.get(n + 1).copied().unwrap_or(nodes.len());
            rest.push(Doc::Line);
            rest.push(self.node(&nodes[cut]));
            rest.push(Doc::text(" "));
            let outer = self.later_operand.replace(true);
            rest.push(self.operands(&nodes[cut + 1..end]));
            self.later_operand.set(outer);
        }
        Doc::group(vec![self.operands(&nodes[..cuts[0]]), Doc::Indent(rest)])
    }

    /// `nodes`, with the calls of a chain that was written on lines of their own, `.name(…)`, kept
    /// on lines of their own, each in a step.
    fn chained(&self, nodes: &[Node]) -> Doc {
        let cuts: Vec<usize> = (nodes.iter().enumerate())
            .filter(|&(k, n)| k > 0 && matches!(n, Node::Tok(i) if self.toks[*i].chain))
            .map(|(k, _)| k)
            .collect();
        let Some(&first) = cuts.first() else {
            return self.spaced(nodes);
        };
        let mut rest = Vec::new();
        for (n, &cut) in cuts.iter().enumerate() {
            let end = cuts.get(n + 1).copied().unwrap_or(nodes.len());
            rest.push(Doc::HardLine { blank: false });
            rest.push(self.spaced(&nodes[cut..end]));
        }
        Doc::Concat(vec![self.spaced(&nodes[..first]), Doc::Indent(rest)])
    }

    fn spaced(&self, nodes: &[Node]) -> Doc {
        let mut docs = Vec::new();
        let mut prev: Option<usize> = None;
        for node in nodes {
            if let Some(p) = prev
                && space(&self.toks[p], &self.toks[self.first(node)])
            {
                docs.push(Doc::text(" "));
            }
            docs.push(self.node(node));
            prev = Some(self.last(node));
        }
        Doc::Concat(docs)
    }
}
