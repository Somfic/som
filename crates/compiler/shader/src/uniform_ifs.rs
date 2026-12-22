//! With `--profile`, the `if`s an `@variant` would help: those that go by a uniform, with a way that has much in it. A GPU
//! may pay for all of a shader's code, whichever way it goes.
//!
//! Each way is counted as it's run, for the report to say whether the code was needed: one a shader always goes costs it
//! nothing it doesn't use. How much is in it is only known once all it calls is translated, so a line stands in for each
//! counter until then.

use std::collections::HashMap;

use som_mir::{Operand, Rvalue, StatementKind};

use crate::body::Body;
use crate::types::Scalar;
use crate::{TALLY, Translator};

/// How many of a shader's are counted: those with most in them, each by two counters.
pub(crate) const MOST: usize = 8;
/// What stands in for the counter of the `n`th: `//? 3 then`.
const STAND_IN: &str = "//? ";
/// As many lines of WGSL as this are much, with no loop and no lookup.
const MANY_LINES: usize = 40;

pub(crate) struct UniformIf {
    /// The uniform it goes by, `layers.leads`.
    uniform: String,
    function: String,
    place: String,
    then: String,
    otherwise: String,
}

/// What code has in it, and in all it calls.
#[derive(Clone, Copy, Default)]
struct Cost {
    lookups: usize,
    loops: usize,
    lines: usize,
}

impl Cost {
    fn add(&mut self, other: Cost) {
        self.lookups += other.lookups;
        self.loops += other.loops;
        self.lines += other.lines;
    }

    fn much(self) -> bool {
        self.lookups > 0 || self.loops > 0 || self.lines >= MANY_LINES
    }

    fn weight(self) -> usize {
        self.lines + self.lookups * 10 + self.loops * 10
    }
}

impl Body<'_> {
    /// The `bool` uniform that `condition` is, or is the opposite of.
    fn goes_by(&self, t: &Translator, condition: &Operand) -> Option<String> {
        let (Operand::Copy(place) | Operand::Move(place)) = condition else {
            return None;
        };
        if let Some(path) = self.uniform_read(t, place) {
            let ty = t.uniform_nodes[&path].ty;
            return matches!(t.scalar(ty), Ok(Some(Scalar::Bool))).then_some(path);
        }
        if !place.projection.is_empty() || self.body.locals[place.local].name.is_some() {
            return None;
        }
        let mut given = (self.body.blocks.iter())
            .flat_map(|b| &b.stmts)
            .filter_map(|s| match &s.kind {
                StatementKind::Assign(to, value) if to.local == place.local => Some(value),
                _ => None,
            });
        match (given.next(), given.next()) {
            (Some(Rvalue::Not(operand)), None) => self.goes_by(t, operand),
            _ => None,
        }
    }

    /// Has the two ways of an `if` on `condition` counted, if it goes by a uniform.
    pub(crate) fn count_ways(
        &self,
        t: &mut Translator,
        condition: &Operand,
        then: &mut Vec<String>,
        otherwise: &mut Vec<String>,
    ) {
        if !t.counting {
            return;
        }
        let Some(uniform) = self.goes_by(t, condition) else {
            return;
        };
        let n = t.uniform_ifs.len();
        t.uniform_ifs.push(UniformIf {
            uniform,
            function: crate::short_fn(&t.mir.funcs[self.func].name),
            place: crate::place(&self.span),
            then: then.join("\n"),
            otherwise: otherwise.join("\n"),
        });
        then.insert(0, format!("{STAND_IN}{n} then"));
        otherwise.insert(0, format!("{STAND_IN}{n} else"));
    }
}

impl Translator<'_> {
    /// Puts the counters in, of those with much in one of their ways, and takes the other stand-ins out.
    pub(crate) fn count_uniform_ifs(&mut self) {
        if self.uniform_ifs.is_empty() {
            return;
        }
        let functions: HashMap<&str, &str> = (self.functions.iter())
            .filter_map(|(prototype, definition)| {
                let name = prototype.strip_prefix("fn ")?.split('(').next()?;
                Some((name, definition.as_str()))
            })
            .collect();
        let mut known = HashMap::new();
        let mut heavy: Vec<(usize, bool, Cost)> = Vec::new();
        for (n, one) in self.uniform_ifs.iter().enumerate() {
            let then = cost(&one.then, &functions, &mut known);
            let otherwise = cost(&one.otherwise, &functions, &mut known);
            let by_then = then.weight() >= otherwise.weight();
            let most = if by_then { then } else { otherwise };
            if most.much() {
                heavy.push((n, by_then, most));
            }
        }
        heavy.sort_by_key(|&(_, _, cost)| std::cmp::Reverse(cost.weight()));
        heavy.truncate(MOST);
        let mut counters = HashMap::new();
        for (
            n,
            by_then,
            Cost {
                lookups,
                loops,
                lines,
            },
        ) in heavy
        {
            let UniformIf {
                uniform,
                function,
                place,
                ..
            } = &self.uniform_ifs[n];
            for (way, much) in [("then", by_then), ("else", !by_then)] {
                let kind = if much { "much" } else { "little" };
                self.tallies.push(format!(
                    "{kind} {uniform} {lookups} {loops} {lines} {function} {place}"
                ));
                counters.insert(format!("{STAND_IN}{n} {way}"), self.tallies.len() - 1);
            }
        }
        for (_, definition) in &mut self.functions {
            if !definition.contains(STAND_IN) {
                continue;
            }
            let mut out = String::with_capacity(definition.len());
            for line in definition.lines() {
                match (line.starts_with(STAND_IN), counters.get(line)) {
                    (true, Some(k)) => out.push_str(&format!("    {TALLY}({k}u);\n")),
                    (true, None) => {}
                    _ => {
                        out.push_str(line);
                        out.push('\n');
                    }
                }
            }
            *definition = out;
        }
    }
}

/// What `text`, WGSL, has in it, and in the `functions` it calls.
fn cost<'a>(
    text: &'a str,
    functions: &HashMap<&str, &'a str>,
    known: &mut HashMap<String, Cost>,
) -> Cost {
    let mut all = Cost::default();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with("//") || line.starts_with("var ") || line == "}" {
            continue;
        }
        all.lines += 1;
        if line.starts_with("loop {") || line.starts_with("for (") {
            all.loops += 1;
        }
        let is_name = |c: char| c.is_alphanumeric() || c == '_';
        for (at, _) in line.match_indices('(') {
            let start = line[..at].rfind(|c| !is_name(c)).map_or(0, |i| i + 1);
            let name = &line[start..at];
            if ["textureSample", "textureLoad", "textureGather"]
                .iter()
                .any(|t| name.starts_with(t))
            {
                all.lookups += 1;
            } else if let Some(definition) = functions.get(name) {
                if let Some(cost) = known.get(name) {
                    all.add(*cost);
                    continue;
                }
                // One that calls itself is an error of its own.
                known.insert(name.to_string(), Cost::default());
                let body = definition.split_once('\n').map_or("", |(_, body)| body);
                let cost = cost(body, functions, known);
                known.insert(name.to_string(), cost);
                all.add(cost);
            }
        }
    }
    all
}
