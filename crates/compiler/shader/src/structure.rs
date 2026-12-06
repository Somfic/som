//! A function's blocks as structured control flow: `if`s and loops with `break` and
//! `continue`, which shading languages have, rather than jumps, which they don't. Not tied
//! to any one language.
//!
//! Blocks are laid out by dominators: a branch's two sides run until the block both reach
//! again (the branch's immediate post-dominator), and a loop is the blocks that jump back to
//! a block dominating them. A jump to the loop's start is a `continue`, to the one block
//! after it a `break`. som's `if`, `while`, `loop`, `for` and `match` give only such shapes;
//! anything else (a `break` out of two loops at once) is `None`, and the caller lays the
//! blocks out another way.
//!
//! A `return` in the middle, `if far { return sky; }`, is a straight run of blocks to a
//! `return` that nothing else jumps into: a dead end, left out when working out where
//! branches meet and how a loop is left, and written where it is. Inside a loop, a `break`
//! is a dead end in the same way when working out where its branches meet.

use som_mir::{BlockId, Body, TerminatorKind};
use std::collections::{HashMap, HashSet};

/// Structured control flow, over a function's blocks.
#[derive(Debug)]
pub(crate) enum Node {
    /// A block's statements: not what it ends with.
    Block(BlockId),
    /// The `Branch` block `on` ends with: its `then`, then its `otherwise`.
    If {
        on: BlockId,
        then: Vec<Node>,
        otherwise: Vec<Node>,
    },
    /// Over and over, until a `Break` or a `Return`; `continuing`, the block a `continue`
    /// goes to before the loop starts again (a `for`'s step), at the end of each time round.
    Loop {
        body: Vec<Node>,
        continuing: Option<BlockId>,
    },
    Break,
    Continue,
    /// What `Return` or `Unreachable` block `from` ends with.
    Return(BlockId),
}

/// `body`'s blocks as structured control flow, or `None` if they can't be.
///
/// A loop's step, the one block going back to its start, is laid out in the loop's body like
/// any other; only where that can't be, a `continue` inside an `if` reaching it past blocks
/// the `if` doesn't, is it the loop's `continuing`.
pub(crate) fn structure(body: &Body) -> Option<Vec<Node>> {
    let graph = Graph::new(body)?;
    [false, true].into_iter().find_map(|steps| {
        let mut s = Structurer {
            graph: &graph,
            emitted: HashSet::new(),
            loops: Vec::new(),
            steps,
        };
        s.seq(graph.entry, None, false)
    })
}

struct Loop {
    header: usize,
    exit: Option<usize>,
    /// The one block going back to the header, when it only does that.
    step: Option<usize>,
    body: HashSet<usize>,
}

struct Structurer<'g> {
    graph: &'g Graph,
    emitted: HashSet<usize>,
    loops: Vec<&'g Loop>,
    /// Each loop's step is its `continuing`.
    steps: bool,
}

enum Jump {
    /// To the next block in sequence.
    Fall,
    /// To where the sequence stops.
    Stop,
    Break,
    Continue,
}

impl Structurer<'_> {
    /// From block `b` until `stop`, or until control leaves. With `in_header`, `b` is the
    /// header of the loop just entered: its body starts with it.
    fn seq(&mut self, mut b: usize, stop: Option<usize>, mut in_header: bool) -> Option<Vec<Node>> {
        let g = self.graph;
        let mut out = Vec::new();
        loop {
            if !in_header {
                if Some(b) == stop {
                    return Some(out);
                }
                if let Some(entered) = g.loops.get(&b) {
                    let continuing = entered.step.filter(|_| self.steps);
                    if let Some(step) = continuing
                        && !self.emitted.insert(step)
                    {
                        return None;
                    }
                    self.loops.push(entered);
                    let inner = self.seq(b, Some(b), true);
                    self.loops.pop();
                    out.push(Node::Loop {
                        body: inner?,
                        continuing: continuing.map(|step| g.ids[step]),
                    });
                    match entered.exit {
                        Some(exit) => {
                            b = exit;
                            continue;
                        }
                        None => return Some(out),
                    }
                }
            }
            in_header = false;
            // Each block once: a second time means this isn't a shape to structure.
            if !self.emitted.insert(b) {
                return None;
            }
            out.push(Node::Block(g.ids[b]));
            match &g.kinds[b] {
                End::Return => {
                    out.push(Node::Return(g.ids[b]));
                    return Some(out);
                }
                End::Goto(to) => match self.jump(*to, stop)? {
                    Jump::Fall => b = *to,
                    Jump::Stop => return Some(out),
                    Jump::Break => {
                        out.push(Node::Break);
                        return Some(out);
                    }
                    Jump::Continue => {
                        out.push(Node::Continue);
                        return Some(out);
                    }
                },
                End::Branch(then, otherwise) => {
                    // Both sides run until they meet again; where that's outside the loop
                    // they're in, each leaves it on its own.
                    let inside = |m: usize| {
                        self.loops.last().is_none_or(|l| {
                            l.body.contains(&m) && m != l.header && Some(m) != self.step(l)
                        })
                    };
                    let ipdom = if self.steps { &g.ipdom_stepped } else { &g.ipdom };
                    let merge = match ipdom[b] {
                        Some(m) if inside(m) => Some(m),
                        _ => stop,
                    };
                    let then = self.side(*then, merge)?;
                    let otherwise = self.side(*otherwise, merge)?;
                    out.push(Node::If {
                        on: g.ids[b],
                        then,
                        otherwise,
                    });
                    match merge {
                        Some(m) if merge != stop => b = m,
                        _ => return Some(out),
                    }
                }
            }
        }
    }

    /// One side of a branch, to `merge`: a jump straight there is nothing.
    fn side(&mut self, to: usize, merge: Option<usize>) -> Option<Vec<Node>> {
        match self.jump(to, merge)? {
            Jump::Stop => Some(Vec::new()),
            Jump::Break => Some(vec![Node::Break]),
            Jump::Continue => Some(vec![Node::Continue]),
            Jump::Fall => self.seq(to, merge, false),
        }
    }

    /// `l`'s step, when it's laid out as the loop's `continuing`.
    fn step(&self, l: &Loop) -> Option<usize> {
        l.step.filter(|_| self.steps)
    }

    fn jump(&self, to: usize, stop: Option<usize>) -> Option<Jump> {
        if Some(to) == stop {
            return Some(Jump::Stop);
        }
        if let Some(innermost) = self.loops.last() {
            if to == innermost.header || Some(to) == self.step(innermost) {
                return Some(Jump::Continue);
            }
            if Some(to) == innermost.exit {
                return Some(Jump::Break);
            }
        }
        // Out of a loop further out: WGSL's `break` and `continue` only leave the innermost.
        let outer = self.loops.iter().rev().skip(1);
        if outer
            .into_iter()
            .any(|l| to == l.header || Some(to) == l.exit || Some(to) == self.step(l))
        {
            return None;
        }
        Some(Jump::Fall)
    }
}

/// What a block ends with, by the indexes of the blocks it goes to.
enum End {
    Goto(usize),
    Branch(usize, usize),
    Return,
}

/// The reachable blocks, numbered from 0 in the order they're reached, with their loops and
/// post-dominators.
struct Graph {
    ids: Vec<BlockId>,
    kinds: Vec<End>,
    entry: usize,
    /// Each loop, by its header.
    loops: HashMap<usize, Loop>,
    /// Each block's immediate post-dominator: `None` past a `return`, or where it never ends.
    ipdom: Vec<Option<usize>>,
    /// The same, with each loop's step laid out as its `continuing`.
    ipdom_stepped: Vec<Option<usize>>,
}

impl Graph {
    /// `None` for a loop with more than one way out.
    fn new(body: &Body) -> Option<Graph> {
        // Reachable blocks, in the order a depth-first walk reaches them.
        let entry = BlockId::new(0);
        let mut index: HashMap<BlockId, usize> = HashMap::new();
        let mut ids = Vec::new();
        let mut stack = vec![entry];
        while let Some(id) = stack.pop() {
            if index.contains_key(&id) {
                continue;
            }
            index.insert(id, ids.len());
            ids.push(id);
            let mut next = body.blocks[id].terminator.kind.successors();
            next.reverse();
            stack.extend(next);
        }
        let kinds: Vec<End> = (ids.iter())
            .map(|&id| match body.blocks[id].terminator.kind {
                TerminatorKind::Goto(to) => End::Goto(index[&to]),
                TerminatorKind::Branch {
                    then, otherwise, ..
                } => End::Branch(index[&then], index[&otherwise]),
                TerminatorKind::Return | TerminatorKind::Unreachable => End::Return,
            })
            .collect();
        // Never reached: not a way out of anything, so not where branches meet.
        let unreachable: Vec<bool> = (ids.iter())
            .map(|&id| matches!(body.blocks[id].terminator.kind, TerminatorKind::Unreachable))
            .collect();
        let n = ids.len();
        let succs: Vec<Vec<usize>> = (kinds.iter())
            .map(|k| match *k {
                End::Goto(to) => vec![to],
                End::Branch(a, b) => vec![a, b],
                End::Return => Vec::new(),
            })
            .collect();
        let mut preds = vec![Vec::new(); n];
        for (from, to) in succs.iter().enumerate() {
            for &t in to {
                preds[t].push(from);
            }
        }
        // The dead ends: one side of a branch going straight on to a `return` that no other
        // block jumps into on the way, `if far { return sky; }`.
        let branch_sides: HashSet<usize> = (kinds.iter())
            .flat_map(|k| match *k {
                End::Branch(a, b) => vec![a, b],
                _ => Vec::new(),
            })
            .collect();
        let dead: Vec<bool> = (0..n)
            .map(|b| {
                if !branch_sides.contains(&b) {
                    return false;
                }
                let mut at = b;
                for _ in 0..=n {
                    match kinds[at] {
                        End::Return => return true,
                        End::Goto(to) if preds[to].len() == 1 => at = to,
                        _ => return false,
                    }
                }
                false
            })
            .collect();
        let idom = dominators(n, 0, &succs, &preds);
        let dominates = |a: usize, mut b: usize| loop {
            if a == b {
                return true;
            }
            match idom[b] {
                Some(up) if up != b => b = up,
                _ => return false,
            }
        };

        // Loops: the blocks jumping back to one dominating them, and what reaches those.
        let mut bodies: HashMap<usize, HashSet<usize>> = HashMap::new();
        for (from, to) in succs.iter().enumerate() {
            for &header in to {
                if !dominates(header, from) {
                    continue;
                }
                let body = bodies
                    .entry(header)
                    .or_insert_with(|| HashSet::from([header]));
                let mut stack = vec![from];
                while let Some(b) = stack.pop() {
                    if body.insert(b) {
                        stack.extend(preds[b].iter().copied());
                    }
                }
            }
        }
        let mut loops = HashMap::new();
        for (header, mut body) in bodies {
            let leaving = |body: &HashSet<usize>| -> HashSet<usize> {
                (body.iter())
                    .flat_map(|&b| succs[b].iter().copied())
                    .filter(|s| !body.contains(s))
                    .collect()
            };
            // A `break` going through blocks of its own to where the loop ends: those are
            // the loop's, so it's left one way.
            let mut exits = leaving(&body);
            loop {
                let folded = exits.iter().find_map(|&e| {
                    let mut run = vec![e];
                    let mut at = e;
                    while let End::Goto(to) = kinds[at] {
                        if exits.contains(&to) && to != e {
                            return Some(run);
                        }
                        if preds[to].len() != 1 || body.contains(&to) || run.contains(&to) {
                            return None;
                        }
                        run.push(to);
                        at = to;
                    }
                    None
                });
                match folded {
                    Some(run) => {
                        body.extend(run);
                        exits = leaving(&body);
                    }
                    None => break,
                }
            }
            // Several `break`s, each going through blocks of its own to the same block after
            // the loop, `let v = f() else break; … if done { break }`: those blocks are the
            // loop's, and the one they all reach its way out. A `return` from inside, a dead
            // end, isn't one of them: it's written where it is.
            let breaks: Vec<usize> = exits.iter().copied().filter(|&e| !dead[e]).collect();
            if breaks.len() > 1 {
                let landing = |e: usize| -> (usize, Vec<usize>) {
                    let mut run = Vec::new();
                    let mut at = e;
                    while preds[at].len() == 1 && !body.contains(&at) && !run.contains(&at) {
                        let End::Goto(to) = kinds[at] else { break };
                        run.push(at);
                        at = to;
                    }
                    (at, run)
                };
                let landings: Vec<(usize, Vec<usize>)> = breaks.iter().map(|&e| landing(e)).collect();
                let target = landings[0].0;
                if !body.contains(&target) && landings.iter().all(|(t, _)| *t == target) {
                    for (_, run) in landings {
                        body.extend(run);
                    }
                    exits = leaving(&body);
                }
            }
            // A `break` with work before it, `if a { if b { … } break; }`: the blocks from
            // where it leaves the loop to where the loop ends are the loop's, when they only
            // lead there and only the loop leads to them.
            if let Some(&natural) = succs[header].iter().find(|s| !body.contains(s)) {
                for e in exits.clone() {
                    if e == natural {
                        continue;
                    }
                    let mut region = HashSet::new();
                    let mut stack = vec![e];
                    let mut fits = true;
                    while let Some(b) = stack.pop() {
                        if b == natural || region.contains(&b) {
                            continue;
                        }
                        if body.contains(&b) || matches!(kinds[b], End::Return) || region.len() > n
                        {
                            fits = false;
                            break;
                        }
                        region.insert(b);
                        stack.extend(succs[b].iter().copied());
                    }
                    let entered_inside = (region.iter()).all(|&b| {
                        preds[b]
                            .iter()
                            .all(|p| body.contains(p) || region.contains(p))
                    });
                    if fits && entered_inside {
                        body.extend(region);
                    }
                }
                exits = leaving(&body);
            }
            // Blocks from `e` on that only return, `if a { return x; } return y;`, entered only
            // from inside the loop: returns, written where they are, not a way out.
            let only_returns = |e: usize, body: &HashSet<usize>| {
                let mut region = HashSet::new();
                let mut stack = vec![e];
                while let Some(b) = stack.pop() {
                    if !region.insert(b) {
                        continue;
                    }
                    if body.contains(&b) || region.len() > n {
                        return false;
                    }
                    stack.extend(succs[b].iter().copied());
                }
                (region.iter()).all(|&b| {
                    preds[b]
                        .iter()
                        .all(|p| body.contains(p) || region.contains(p))
                })
            };
            // A `return` from inside it isn't a way out it has to be laid out around: its own
            // way out is the one that isn't, or the header's.
            if exits.len() > 1 {
                let living: HashSet<usize> = (exits.iter().copied())
                    .filter(|&e| !dead[e] && !only_returns(e, &body))
                    .collect();
                // All of them return: the header's is the way out, `for … { … return x; } y`;
                // or, in a `loop` with none, the one more than a dead end leads to, where its
                // `break`s land, `loop { … break … } return false`.
                let own: HashSet<usize> = (exits.iter().copied())
                    .filter(|e| succs[header].contains(e))
                    .take(1)
                    .collect();
                let shared: HashSet<usize> = (exits.iter().copied()).filter(|&e| !dead[e]).collect();
                exits = match living.len() {
                    0 if own.is_empty() && shared.len() == 1 => shared,
                    0 => own,
                    _ => living,
                };
            }
            // Two ways out: no one `break` is both. Left to the caller's other layout.
            if exits.len() > 1 {
                return None;
            }
            let back: Vec<usize> = (body.iter().copied())
                .filter(|&b| succs[b].contains(&header))
                .collect();
            let step = match back[..] {
                [b] if b != header && matches!(kinds[b], End::Goto(_)) => Some(b),
                _ => None,
            };
            loops.insert(
                header,
                Loop {
                    header,
                    exit: exits.into_iter().next(),
                    step,
                    body,
                },
            );
        }

        // Post-dominators: where a branch's sides meet again. Where they only meet at the
        // end, because one side returns early, where the others meet without the dead ends.
        let all = post_dominators(&succs, &unreachable, |_| false);
        // Both sides returning, `if a { return x } return y` at the function's end: the other
        // side is the way on there, or what comes before the branch would never meet anything.
        // In a loop such a branch is a dead end as a whole, a `match` arm that returns.
        let mut ends = dead.clone();
        for (at, kind) in kinds.iter().enumerate() {
            if let End::Branch(a, b) = *kind
                && a != b
                && !loops.keys().any(|&header| dominates(header, at))
                && dead[a]
                && dead[b]
            {
                ends[b] = false;
            }
        }
        let living = post_dominators(&succs, &unreachable, |b| ends[b]);
        // Inside a loop, a `break` is a dead end too: in `if a { if b { break; } } rest` both
        // `if`s meet at `rest`, though over the whole function they only meet after the loop.
        // So each loop's blocks have their own post-dominators, as if each pass through it
        // ended where it goes back to the header, and its `break`s weren't there.
        let mut unbroken: Vec<Option<usize>> = vec![None; n];
        let mut innermost: Vec<Option<usize>> = vec![None; n];
        for l in loops.values() {
            for &b in &l.body {
                if innermost[b].is_none_or(|i: usize| loops[&i].body.len() > l.body.len()) {
                    innermost[b] = Some(l.header);
                }
            }
        }
        for l in loops.values() {
            // Node `n` is where a pass ends: the header, the next time round.
            let back = n;
            let breaks = |b: usize| b != l.header && l.exit.is_some_and(|e| succs[b].contains(&e));
            let within: Vec<Vec<usize>> = (0..=n)
                .map(|b| {
                    if b == n || !l.body.contains(&b) {
                        return Vec::new();
                    }
                    let to = succs[b]
                        .iter()
                        .map(|&s| if s == l.header { back } else { s });
                    to.filter(|&s| s == back || l.body.contains(&s)).collect()
                })
                .collect();
            let mut never = unreachable.clone();
            never.push(false);
            let left_out = |b: usize| b < n && (!l.body.contains(&b) || breaks(b) || dead[b]);
            let pdom = post_dominators(&within, &never, left_out);
            for &b in &l.body {
                if innermost[b] == Some(l.header) {
                    unbroken[b] = pdom[b].filter(|&p| p != back);
                }
            }
        }
        // Where a branch's two sides join again inside a loop, when one of them can go round
        // again first, `if leaf { … } else { if near { continue; } … } rest`: going round
        // isn't a way the sides meet, so no block post-dominates the branch, but `rest` is
        // where the blocks each side leads to meet, the one block in both their dominance
        // frontiers. A side that's already that block, with no blocks of its own, is it.
        let mut frontier: Vec<HashSet<usize>> = vec![HashSet::new(); n];
        for b in 0..n {
            if preds[b].len() < 2 {
                continue;
            }
            let Some(up) = idom[b] else { continue };
            for &p in &preds[b] {
                let mut runner = p;
                while runner != up && idom[runner].is_some() {
                    if !frontier[runner].insert(b) {
                        break;
                    }
                    match idom[runner] {
                        Some(next) if next != runner => runner = next,
                        _ => break,
                    }
                }
            }
        }
        let joined = |b: usize, step: Option<usize>| -> Option<usize> {
            let End::Branch(then, otherwise) = kinds[b] else {
                return None;
            };
            let reach = |side: usize| -> HashSet<usize> {
                if idom[side] == Some(b) {
                    frontier[side].clone()
                } else {
                    HashSet::from([side])
                }
            };
            let both: Vec<usize> = reach(then).intersection(&reach(otherwise)).copied().collect();
            let header = innermost[b]?;
            let mut inside = (both.into_iter())
                .filter(|&m| m != header && Some(m) != step && loops[&header].body.contains(&m));
            let m = inside.next()?;
            inside.next().is_none().then_some(m)
        };
        let ipdom = (0..n)
            .map(|b| {
                let merge = all[b].or(living[b]);
                // A header's other side is the loop's way out, `while go { … }`: laid out as it
                // was. Unless both stay in the loop, `loop { if leaf { … } else { … } … }`: then
                // it's a branch like any other in it.
                let stays = |h: usize| succs[b].iter().all(|s| loops[&h].body.contains(s));
                let Some(header) = innermost[b].filter(|&h| h != b || stays(h)) else {
                    return merge;
                };
                let body = &loops[&header].body;
                let inside = |m: Option<usize>| m.is_some_and(|m| body.contains(&m) && m != header);
                if inside(merge) {
                    merge
                } else if inside(unbroken[b]) {
                    unbroken[b]
                } else if let Some(m) = joined(b, None).filter(|&m| inside(Some(m))) {
                    Some(m)
                } else {
                    merge
                }
            })
            .collect::<Vec<_>>();
        // With a loop's step as its `continuing`, sides meeting only there don't meet: where
        // they'd otherwise join, `if a { if b { continue } … } rest` at `rest`, is the merge.
        let ipdom_stepped = (0..n)
            .map(|b| {
                let step = innermost[b].and_then(|h| loops[&h].step);
                match ipdom[b] {
                    Some(m) if Some(m) == step => joined(b, step).or(Some(m)),
                    m => m,
                }
            })
            .collect();

        Some(Graph {
            ids,
            kinds,
            entry: 0,
            loops,
            ipdom,
            ipdom_stepped,
        })
    }
}

/// Each block's immediate post-dominator, `None` where it's the end: the dominators of the
/// graph turned around, from one exit after every `return`. A block `left_out` is as if it
/// weren't there.
fn post_dominators(
    succs: &[Vec<usize>],
    unreachable: &[bool],
    left_out: impl Fn(usize) -> bool,
) -> Vec<Option<usize>> {
    let n = succs.len();
    let exit = n;
    let mut rsuccs = vec![Vec::new(); n + 1];
    let mut rpreds = vec![Vec::new(); n + 1];
    for (from, to) in succs.iter().enumerate() {
        if left_out(from) {
            continue;
        }
        if to.is_empty() && !unreachable[from] {
            rsuccs[exit].push(from);
            rpreds[from].push(exit);
        }
        for &t in to.iter().filter(|&&t| !left_out(t)) {
            rsuccs[t].push(from);
            rpreds[from].push(t);
        }
    }
    let ipdom = dominators(n + 1, exit, &rsuccs, &rpreds);
    (0..n).map(|b| ipdom[b].filter(|&p| p != exit)).collect()
}

/// Each node's immediate dominator, from `entry` (Cooper, Harvey and Kennedy's iteration):
/// `entry`'s is itself, and an unreachable node's `None`.
fn dominators(
    n: usize,
    entry: usize,
    succs: &[Vec<usize>],
    preds: &[Vec<usize>],
) -> Vec<Option<usize>> {
    // Reverse postorder from `entry`.
    let mut order = Vec::new();
    let mut seen = vec![false; n];
    let mut stack = vec![(entry, 0)];
    seen[entry] = true;
    while let Some((node, child)) = stack.pop() {
        if let Some(&next) = succs[node].get(child) {
            stack.push((node, child + 1));
            if !seen[next] {
                seen[next] = true;
                stack.push((next, 0));
            }
        } else {
            order.push(node);
        }
    }
    order.reverse();
    let mut rank = vec![usize::MAX; n];
    for (i, &node) in order.iter().enumerate() {
        rank[node] = i;
    }
    let mut idom: Vec<Option<usize>> = vec![None; n];
    idom[entry] = Some(entry);
    let intersect = |idom: &[Option<usize>], mut a: usize, mut b: usize| {
        while a != b {
            while rank[a] > rank[b] {
                a = idom[a].expect("processed");
            }
            while rank[b] > rank[a] {
                b = idom[b].expect("processed");
            }
        }
        a
    };
    let mut changed = true;
    while changed {
        changed = false;
        for &node in order.iter().skip(1) {
            let mut new = None;
            for &p in &preds[node] {
                if idom[p].is_none() {
                    continue;
                }
                new = Some(match new {
                    None => p,
                    Some(current) => intersect(&idom, p, current),
                });
            }
            if new.is_some() && idom[node] != new {
                idom[node] = new;
                changed = true;
            }
        }
    }
    idom
}
