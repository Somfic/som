//! What's known of a variable where it's used, for an editor to say on hover: how far it
//! goes, and what it's known to be below or above. Only worked out when asked for.

use som_ast::{Expr, Id};

use crate::facts::Term;
use crate::{Place, Prover};

/// What's known of a variable at a use, as it holds every time that use is gone through.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Knowledge {
    /// The least and most it's known to be, where that's narrower than its type has room for.
    pub range: Option<(i128, i128)>,
    /// How it compares with other places: `i < xs.len`, `a >= b`.
    pub relations: Vec<String>,
}

impl Knowledge {
    /// What's known, as it's said: `0 <= i <= 9`, `i < xs.len`, never 0. Nothing if nothing is.
    pub fn say(&self, name: &str) -> Vec<String> {
        let mut said = Vec::new();
        if let Some((least, most)) = self.range {
            said.push(match (least == most, least, most) {
                (true, _, _) => format!("{name} = {least}"),
                _ => format!("{least} <= {name} <= {most}"),
            });
            if least > 0 || most < 0 {
                said.push(format!("{name} is never 0"));
            }
        }
        said.extend(self.relations.iter().cloned());
        said
    }
}

impl Prover<'_> {
    /// The integer variable or field `id`, where it's used: what's known of it now.
    pub(crate) fn note_known(&mut self, id: Id<Expr>) {
        if !self.knowing || self.quiet || self.trying > 0 {
            return;
        }
        if !matches!(self.ast.exprs[id], Expr::Var(_) | Expr::Field { .. }) || !self.is_integer(id) {
            return;
        }
        let Some(place) = self.place_of(id) else {
            return;
        };
        let limits = self.int_limits(id);
        // Narrower than the type says; a type's own room says nothing.
        let range = self.range_of(id).filter(|&r| Some(r) != limits);
        let subject = self.ast.exprs.span(id).get_text().to_string();
        let me = Term::Place(place.clone());
        let mut relations = Vec::new();
        for other in self.facts.places() {
            if other == place {
                continue;
            }
            let Some(name) = self.place_name(&other) else {
                continue;
            };
            let theirs = Term::Place(other);
            let above = self.facts.bound(&me, &theirs);
            let below = self.facts.bound(&theirs, &me);
            let relation = match (above, below) {
                (Some(0), Some(0)) => format!("{subject} == {name}"),
                (Some(-1), _) => format!("{subject} < {name}"),
                (_, Some(-1)) => format!("{subject} > {name}"),
                (Some(0), _) => format!("{subject} <= {name}"),
                (_, Some(0)) => format!("{subject} >= {name}"),
                _ => continue,
            };
            relations.push(relation);
        }
        match self.known.get_mut(&id) {
            None => {
                self.known.insert(id, Knowledge { range, relations });
            }
            Some(seen) => {
                seen.range = match (seen.range, range) {
                    (Some((a, b)), Some((c, d))) => Some((a.min(c), b.max(d))),
                    _ => None,
                };
                seen.relations.retain(|r| relations.contains(r));
            }
        }
    }

    /// How a place is written: `i`, `xs.len`, `p.x`. Not what's worked out of others.
    fn place_name(&self, place: &Place) -> Option<String> {
        match place {
            Place::Path { root, path } => {
                let mut name = self.names.def(*root).name.to_string();
                // The variable `let (a, b) = …` keeps the tuple in, which no code can name.
                if name.starts_with(' ') {
                    return None;
                }
                for part in path {
                    match part.starts_with(|c: char| c.is_ascii_digit()) {
                        true => name.push_str(&format!("[{part}]")),
                        false => name.push_str(&format!(".{part}")),
                    }
                }
                Some(name)
            }
            Place::Len(root) => Some(format!("{}.len", self.names.def(*root).name)),
            _ => None,
        }
    }
}
