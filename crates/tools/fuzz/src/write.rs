//! Writes a random som program that type-checks by construction. What it's after is code the
//! prover has to think about: an index, a subtraction or a division behind a guard that is
//! sometimes right and sometimes nearly right, with statements between the guard and the use
//! that may or may not change what it said.
//!
//! The program is a function `f(xs, a, b)` over a slice, a list and an array, and a `main` that
//! calls it for every small length and argument, printing a checksum. Every number is small, so
//! a loop always ends and a guard is true some of the time and false some of the time.

use crate::rng::Rng;

const PRELUDE: &str = "use som::io

fn bump(v: &mut usize) { *v += 1 }

fn reset(v: &mut usize) { *v = 0 }

@require i < xs.len
fn at(xs: &[i64], i: usize) -> i64 = xs[i]

@require n > 0
@contract result < n
fn wrap(i: usize, n: usize) -> usize = i % n
";

const MAIN: &str = "
fn main() {
    let mut total: i64 = 0
    for len in 0..5 {
        let mut xs: List<i64> = List::empty()
        for j in 0..len { xs.push((j as i64) * 3 + 1) }
        for a in 0..6 {
            for b in 0..6 { total = total +% f(xs.as_slice(), a, b) }
        }
    }
    println(\"{total}\")
}
";

/// The smaller or larger of two numbers, written `usize::op(l, r)`: `(k * 2).min(b)` of a loop
/// variable `k` is an `i32`.
fn minmax(op: &str, l: &str, r: &str) -> String {
    format!("usize::{op}({l}, {r})")
}

#[derive(Clone, Copy, PartialEq)]
enum Coll {
    Xs,
    Ys,
    Arr,
}

impl Coll {
    fn name(self) -> &'static str {
        match self {
            Coll::Xs => "xs",
            Coll::Ys => "ys",
            Coll::Arr => "arr",
        }
    }

    fn len(self) -> String {
        format!("{}.len", self.name())
    }
}

struct Var {
    name: String,
    mutable: bool,
}

/// What a guard protects.
enum Use {
    Index(Coll, String),
    At(Coll, String),
    Wrap(Coll, String),
    Clamp(Coll, String),
    Sub(String, String),
    Div(String, String),
    Rem(String, String),
}

pub struct Gen {
    rng: Rng,
    out: String,
    indent: usize,
    vars: Vec<Var>,
    next: usize,
    loops: usize,
    budget: i32,
}

pub fn program(seed: u64) -> String {
    let mut g = Gen {
        rng: Rng::new(seed),
        out: String::new(),
        indent: 1,
        vars: Vec::new(),
        next: 0,
        loops: 0,
        budget: 0,
    };
    g.budget = 4 + g.rng.below(12) as i32;
    g.function();
    format!("{PRELUDE}\n{}{MAIN}", g.out)
}

impl Gen {
    fn line(&mut self, text: &str) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn fresh(&mut self, prefix: &str) -> String {
        self.next += 1;
        format!("{prefix}{}", self.next)
    }

    fn function(&mut self) {
        self.out.push_str("fn f(xs: &[i64], a: usize, b: usize) -> i64 {\n");
        self.line("let mut acc: i64 = 0");
        self.line("let mut ys: List<i64> = List::from(xs)");
        self.line("let mut arr: [i64; 4] = [1, 2, 3, 4]");
        self.line("let mut p: usize = a");
        self.line("let mut q: usize = b");
        for (name, mutable) in [("a", false), ("b", false), ("p", true), ("q", true)] {
            self.vars.push(Var {
                name: name.to_string(),
                mutable,
            });
        }
        while self.budget > 0 {
            self.stmt(0);
        }
        self.line("acc");
        self.out.push_str("}\n");
    }

    // ----- expressions -----

    fn coll(&mut self) -> Coll {
        *self.rng.pick(&[Coll::Xs, Coll::Ys, Coll::Arr])
    }

    fn var(&mut self) -> String {
        let i = self.rng.below(self.vars.len());
        self.vars[i].name.clone()
    }

    fn uexpr(&mut self, depth: usize) -> String {
        let leaf = depth >= 2 || self.rng.chance(35);
        if leaf {
            return match self.rng.below(10) {
                0..=5 => self.var(),
                6..=7 => format!("{}usize", self.rng.below(6)),
                _ => {
                    let c = self.coll();
                    c.len()
                }
            };
        }
        let l = self.uexpr(depth + 1);
        match self.rng.below(24) {
            0..=4 => {
                let r = self.uexpr(depth + 1);
                format!("({l} + {r})")
            }
            12 => {
                let r = self.uexpr(depth + 1);
                format!("({l} - {r})")
            }
            5..=6 => format!("({l} * {})", 1 + self.rng.below(3)),
            7..=8 => format!("({l} / {})", 1 + self.rng.below(3)),
            13..=14 => format!("({l} % {})", 1 + self.rng.below(3)),
            9..=10 => {
                let r = self.uexpr(depth + 1);
                minmax("min", &l, &r)
            }
            11 | 15 => {
                let r = self.uexpr(depth + 1);
                minmax("max", &l, &r)
            }
            16..=18 => {
                let r = self.uexpr(depth + 1);
                format!("({l} -| {r})")
            }
            19..=22 => {
                let r = self.uexpr(depth + 1);
                format!("({l} +% {r})")
            }
            _ => format!("({l} +% 1usize)"),
        }
    }

    /// An expression that's never wrong to write: no `-`, no `/`, no `%` of what might be 0.
    fn safe_uexpr(&mut self) -> String {
        match self.rng.below(6) {
            0..=2 => self.var(),
            3 => format!("{}usize", self.rng.below(6)),
            4 => {
                let (l, r) = (self.var(), self.var());
                format!("{l}.min({r})")
            }
            _ => {
                let c = self.coll();
                c.len()
            }
        }
    }

    fn cmp(&mut self) -> &'static str {
        self.rng.pick(&["<", "<=", ">", ">=", "==", "!="])
    }

    fn cond(&mut self, depth: usize) -> String {
        if depth < 1 && self.rng.chance(30) {
            let (l, r) = (self.cond(depth + 1), self.cond(depth + 1));
            let op = if self.rng.chance(50) { "&&" } else { "||" };
            return format!("{l} {op} {r}");
        }
        if depth < 1 && self.rng.chance(8) {
            return format!("!({})", self.cond(depth + 1));
        }
        let (l, r) = (self.uexpr(1), self.uexpr(1));
        let op = self.cmp();
        format!("({l} {op} {r})")
    }

    // ----- statements -----

    fn block(&mut self, depth: usize, most: usize) {
        let mark = self.vars.len();
        self.indent += 1;
        for _ in 0..1 + self.rng.below(most) {
            self.stmt(depth + 1);
        }
        self.indent -= 1;
        self.vars.truncate(mark);
    }

    fn exit(&mut self) -> &'static str {
        if self.loops > 0 && self.rng.chance(60) {
            if self.rng.chance(50) { "break" } else { "continue" }
        } else {
            "return acc"
        }
    }

    fn stmt(&mut self, depth: usize) {
        self.budget -= 1;
        let nest = depth < 3;
        let roll = self.rng.below(100);
        match roll {
            0..=9 => {
                let name = self.fresh("v");
                let mutable = self.rng.chance(60);
                let e = self.uexpr(0);
                let m = if mutable { "mut " } else { "" };
                self.line(&format!("let {m}{name}: usize = {e}"));
                self.vars.push(Var { name, mutable });
            }
            10..=19 => {
                if let Some(v) = self.mutable_var() {
                    let text = match self.rng.below(5) {
                        0 => format!("{v} = {}", self.uexpr(0)),
                        1 => format!("{v} = {}", self.safe_uexpr()),
                        2 => format!("{v} += {}", 1 + self.rng.below(2)),
                        3 => format!("{v} -= {}", 1 + self.rng.below(2)),
                        _ => format!("{v} = ({v} + 1).min({})", self.safe_uexpr()),
                    };
                    self.line(&text);
                }
            }
            20..=24 => {
                if let Some(v) = self.mutable_var() {
                    let f = if self.rng.chance(70) { "bump" } else { "reset" };
                    self.line(&format!("{f}(&mut {v})"));
                }
            }
            25..=32 => self.collection_change(),
            33..=58 => self.guarded(depth),
            59..=72 if nest => {
                let c = self.cond(0);
                self.line(&format!("if {c} {{"));
                self.block(depth, 3);
                if self.rng.chance(40) {
                    self.line("} else {");
                    self.block(depth, 3);
                }
                self.line("}");
            }
            73..=82 if nest => {
                let k = self.fresh("k");
                let bound = match self.rng.below(3) {
                    0 => self.coll().len(),
                    1 => minmax("min", &self.uexpr(1), "6usize"),
                    _ => format!("{}usize", self.rng.below(5)),
                };
                self.line(&format!("for {k} in 0..{bound} {{"));
                self.vars.push(Var {
                    name: k,
                    mutable: false,
                });
                self.loops += 1;
                self.block(depth, 4);
                self.loops -= 1;
                self.vars.pop();
                self.line("}");
            }
            83..=89 if nest => {
                let fuel = self.fresh("fuel");
                let c = self.cond(0);
                self.line(&format!("let mut {fuel}: usize = 0"));
                self.line(&format!("while {fuel} < 6 && {c} {{"));
                self.indent += 1;
                self.line(&format!("{fuel} += 1"));
                self.indent -= 1;
                self.loops += 1;
                self.block(depth, 4);
                self.loops -= 1;
                self.line("}");
            }
            90..=94 => {
                let c = self.cond(0);
                let e = self.exit();
                self.line(&format!("if {c} {{ {e} }}"));
            }
            _ => {
                let e = self.uexpr(0);
                let c = self.coll();
                self.line(&format!("acc = acc +% ({e} as i64) +% (({} + 1) as i64)", c.len()));
            }
        }
    }

    fn mutable_var(&mut self) -> Option<String> {
        let mutable: Vec<String> = (self.vars.iter())
            .filter(|v| v.mutable)
            .map(|v| v.name.clone())
            .collect();
        if mutable.is_empty() {
            None
        } else {
            Some(self.rng.pick(&mutable).clone())
        }
    }

    /// A change to the list or the array that can move what's known of them.
    fn collection_change(&mut self) {
        match self.rng.below(7) {
            0 | 1 => self.line("ys.push(acc)"),
            2 => self.line("acc = acc +% (ys.pop() else 0)"),
            3 => self.line("ys.clear()"),
            4 => {
                let e = self.uexpr(1);
                self.line(&format!("ys.push(({e}) as i64)"));
            }
            _ => self.line("acc = acc +% 1"),
        }
    }

    // ----- a guard, and what it protects -----

    fn random_use(&mut self) -> Use {
        let e = self.uexpr(0);
        match self.rng.below(10) {
            0..=3 => {
                let c = self.coll();
                Use::Index(c, e)
            }
            4 => {
                let c = *self.rng.pick(&[Coll::Xs, Coll::Ys]);
                Use::At(c, e)
            }
            5 => {
                let c = self.coll();
                Use::Wrap(c, e)
            }
            6 => {
                let c = self.coll();
                Use::Clamp(c, e)
            }
            7 => Use::Sub(e, self.uexpr(0)),
            8 => Use::Div(e, self.uexpr(0)),
            _ => Use::Rem(e, self.uexpr(0)),
        }
    }

    /// A condition that makes the use safe, or one that looks as if it does.
    fn guard(&mut self, u: &Use) -> String {
        let extra = self.cond(1);
        let pick = |rng: &mut Rng, right: &[String], wrong: &[String]| -> String {
            if rng.chance(78) { rng.pick(right).clone() } else { rng.pick(wrong).clone() }
        };
        match u {
            Use::Index(c, e) | Use::At(c, e) => {
                let len = c.len();
                let ok = [
                    format!("({e} < {len})"),
                    format!("({e} + 1 < {len})"),
                    format!("({len} > {e})"),
                    format!("(!({e} >= {len}))"),
                    format!("({e} < {len} && {extra})"),
                ];
                let bad = [
                    format!("({e} <= {len})"),
                    format!("({e} != {len})"),
                    format!("({e} < {len} + 1)"),
                    format!("({e} < {len} || {extra})"),
                    format!("({extra})"),
                ];
                pick(&mut self.rng, &ok, &bad)
            }
            Use::Wrap(c, _) | Use::Clamp(c, _) => {
                let len = c.len();
                let ok = [format!("({len} > 0)"), format!("({len} != 0)"), format!("({len} >= 1)")];
                let bad = [format!("({len} >= 0)"), format!("({extra})"), format!("({len} != 1)")];
                pick(&mut self.rng, &ok, &bad)
            }
            Use::Sub(l, r) => {
                let ok = [format!("({l} >= {r})"), format!("({l} > {r})"), format!("({r} <= {l})")];
                let bad = [
                    format!("({l} + 1 >= {r})"),
                    format!("({l} != {r})"),
                    format!("({l} >= {r} || {extra})"),
                    format!("({r} < {l} + 2)"),
                ];
                pick(&mut self.rng, &ok, &bad)
            }
            Use::Div(_, r) | Use::Rem(_, r) => {
                let ok = [format!("({r} != 0)"), format!("({r} > 0)"), format!("({r} >= 1)")];
                let bad = [format!("({r} >= 0)"), format!("({r} != 1)"), format!("({extra})")];
                pick(&mut self.rng, &ok, &bad)
            }
        }
    }

    fn use_text(&mut self, u: &Use) -> String {
        match u {
            Use::Index(c, e) => {
                let read = format!("acc = acc +% {}[{e}]", c.name());
                if *c != Coll::Xs && self.rng.chance(30) {
                    format!("{}[{e}] = acc", c.name())
                } else {
                    read
                }
            }
            Use::At(c, e) => match c {
                Coll::Ys => format!("acc = acc +% at(ys.as_slice(), {e})"),
                _ => format!("acc = acc +% at(xs, {e})"),
            },
            Use::Wrap(c, e) => format!("acc = acc +% {}[wrap({e}, {})]", c.name(), c.len()),
            Use::Clamp(c, e) => format!("acc = acc +% {}[{}]", c.name(), minmax("min", e, &format!("{} - 1", c.len()))),
            Use::Sub(l, r) => format!("acc = acc +% (({l} - {r}) as i64)"),
            Use::Div(l, r) => format!("acc = acc +% (({l} / {r}) as i64)"),
            Use::Rem(l, r) => format!("acc = acc +% (({l} % {r}) as i64)"),
        }
    }

    /// A guard, some statements that may change what it said, and the use.
    fn guarded(&mut self, depth: usize) {
        let u = self.random_use();
        let g = self.guard(&u);
        let between = if self.rng.chance(45) { 1 + self.rng.below(2) } else { 0 };
        let form = self.rng.below(10);
        let use_text = self.use_text(&u);
        if form < 6 {
            let mark = self.vars.len();
            self.line(&format!("if {g} {{"));
            self.indent += 1;
            for _ in 0..between {
                self.stmt(depth + 2);
            }
            self.line(&use_text);
            self.indent -= 1;
            self.vars.truncate(mark);
            self.line("}");
        } else if form < 9 {
            let e = self.exit();
            self.line(&format!("if !({g}) {{ {e} }}"));
            for _ in 0..between {
                self.stmt(depth + 2);
            }
            self.line(&use_text);
        } else {
            self.line(&format!("if !({g}) {{ acc = acc +% 1 }} else {{"));
            self.indent += 1;
            self.line(&use_text);
            self.indent -= 1;
            self.line("}");
        }
    }
}
