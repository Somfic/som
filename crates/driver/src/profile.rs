//! What a program built with `--profile` measured, as it writes it for `som run` (see
//! `som_codegen`'s `profile.rs`): its functions, how they called each other, and the GPU's
//! passes. Times are in nanoseconds, without what timing them cost.

use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct Profile {
    /// From the program's start to its end.
    pub whole: u64,
    /// Of that, about how long timing its calls took.
    pub timing: u64,
    /// Where the trace for <https://ui.perfetto.dev> went.
    pub trace: Option<PathBuf>,
    /// The frames the program showed, if it said, and from the end of the first to the end of
    /// the last.
    pub frames: u64,
    pub frames_took: u64,
    pub functions: Vec<Function>,
    /// The call tree: each function as called by way of one path of calls, parents first.
    pub nodes: Vec<Node>,
    pub passes: Vec<Pass>,
    /// What was copied to the GPU and back, by what it was.
    pub transfers: Vec<Transfer>,
}

/// Bytes copied between the program and the GPU, of one kind, `buffers` or `uniforms`, by one
/// call.
#[derive(Debug)]
pub struct Transfer {
    pub what: String,
    /// Read back from the GPU, rather than sent to it.
    pub back: bool,
    pub bytes: u64,
    pub times: u64,
    /// The call that copied them, into [`Profile::nodes`]: `None` outside any.
    pub node: Option<usize>,
}

#[derive(Debug)]
pub struct Function {
    pub name: String,
    /// `file.som:line`.
    pub place: String,
    pub calls: u64,
    /// In the function itself, not in what it calls.
    pub own: u64,
    pub total: u64,
}

#[derive(Debug)]
pub struct Node {
    /// Into [`Profile::nodes`]; `None` for the calls the program starts with.
    pub parent: Option<usize>,
    /// Into [`Profile::functions`].
    pub function: usize,
    pub calls: u64,
    pub own: u64,
    pub total: u64,
}

#[derive(Debug)]
pub struct Pass {
    /// Where its shader is written: `main.som:12`, and its name if it isn't a closure.
    pub name: String,
    /// Those timed, how long they took in all, and the threads that ran them, those whose
    /// number is known.
    pub passes: u64,
    pub total: u64,
    pub threads: u64,
    /// All it ran, timed or not (not every pass's time comes back), and their threads.
    pub ran: u64,
    pub all_threads: u64,
    /// What each of its threads is: `pixel`, `element`, or just `thread` if it's not known.
    pub each: String,
    /// What kind of shader it is: `fragment`, `compute`, `vertex`, or just `shader` if it's not
    /// known.
    pub stage: String,
    /// What its shader counted it ran, in them all: calls and loops.
    pub tallies: Vec<Tally>,
    /// Its `if`s that go by a uniform, with much in one of their ways.
    pub uniform_ifs: Vec<UniformIf>,
}

/// An `if` of a shader that goes by a uniform, so an `@variant` could be before it: how many
/// times it went the way with much in it, and the other, and what's in the first.
#[derive(Debug)]
pub struct UniformIf {
    pub uniform: String,
    pub function: String,
    pub place: String,
    pub much: u64,
    pub little: u64,
    pub lookups: u64,
    pub loops: u64,
    pub lines: u64,
}

/// How many times a shader ran a function, or went round a loop.
#[derive(Debug)]
pub struct Tally {
    /// A loop, not a call.
    pub looped: bool,
    /// The function, or the one the loop is in.
    pub function: String,
    /// Where it is: `main.som:12`.
    pub place: String,
    pub count: u64,
}

impl Pass {
    /// One way of an `if` that goes by a uniform, `count` times: `what` is the uniform, the lookups, loops and lines in the
    /// way with much in it, and the function it's in.
    fn count_way(&mut self, much: bool, what: &[&str], place: &str, count: u64) -> Option<()> {
        let [uniform, lookups, loops, lines, function @ ..] = what else {
            return None;
        };
        let known = (self.uniform_ifs.iter()).position(|one| one.place == place && one.uniform == *uniform);
        let at = known.unwrap_or(self.uniform_ifs.len());
        if known.is_none() {
            self.uniform_ifs.push(UniformIf {
                uniform: uniform.to_string(),
                function: function.join(" "),
                place: place.to_string(),
                much: 0,
                little: 0,
                lookups: lookups.parse().ok()?,
                loops: loops.parse().ok()?,
                lines: lines.parse().ok()?,
            });
        }
        let one = &mut self.uniform_ifs[at];
        match much {
            true => one.much += count,
            false => one.little += count,
        }
        Some(())
    }
}

impl Profile {
    /// The profile at `path`, if the program got to write one.
    pub fn read(path: &Path) -> Option<Profile> {
        Profile::parse(&std::fs::read_to_string(path).ok()?)
    }

    pub fn parse(text: &str) -> Option<Profile> {
        let mut profile = Profile::default();
        for line in text.lines() {
            let fields: Vec<&str> = line.split('\t').collect();
            let n = |i: usize| fields.get(i)?.parse::<u64>().ok();
            match fields[0] {
                "whole" => (profile.whole, profile.timing) = (n(1)?, n(2)?),
                "trace" => profile.trace = Some(PathBuf::from(fields.get(1)?)),
                "frames" => (profile.frames, profile.frames_took) = (n(1)?, n(2)?),
                "site" => profile.functions.push(Function {
                    calls: n(1)?,
                    own: n(2)?,
                    total: n(3)?,
                    name: fields.get(4)?.to_string(),
                    place: fields.get(5)?.to_string(),
                }),
                "node" => profile.nodes.push(Node {
                    parent: n(1)?.checked_sub(1).map(|p| p as usize),
                    function: n(2)? as usize,
                    calls: n(3)?,
                    own: n(4)?,
                    total: n(5)?,
                }),
                "gpu" => profile.passes.push(Pass {
                    passes: n(1)?,
                    total: n(2)?,
                    threads: n(3)?,
                    ran: n(4)?,
                    all_threads: n(5)?,
                    each: fields.get(6)?.to_string(),
                    stage: fields.get(7)?.to_string(),
                    name: fields.get(8)?.to_string(),
                    tallies: Vec::new(),
                    uniform_ifs: Vec::new(),
                }),
                "transfer" => profile.transfers.push(Transfer {
                    back: n(1)? == 1,
                    bytes: n(2)?,
                    times: n(3)?,
                    node: n(4)?.checked_sub(1).map(|p| p as usize),
                    what: fields.get(5)?.to_string(),
                }),
                // `fn radiance main.som:150`, or `loop radiance main.som:160`: the shader's before.
                "count" => {
                    let words: Vec<&str> = fields.get(2)?.split(' ').collect();
                    let [kind, function @ .., place] = &words[..] else {
                        return None;
                    };
                    let pass = profile.passes.last_mut()?;
                    if matches!(*kind, "much" | "little") {
                        pass.count_way(*kind == "much", function, place, n(1)?)?;
                        continue;
                    }
                    pass.tallies.push(Tally {
                        looped: *kind == "loop",
                        function: function.join(" "),
                        place: place.to_string(),
                        count: n(1)?,
                    });
                }
                _ => {}
            }
        }
        let nodes = profile.nodes.len();
        profile
            .transfers
            .retain(|t| t.node.is_none_or(|n| n < nodes));
        let valid = |&i: &usize| i < profile.functions.len();
        let parents_first = (profile.nodes.iter().enumerate())
            .all(|(i, node)| node.parent.is_none_or(|p| p < i) && valid(&node.function));
        parents_first.then_some(profile)
    }

    /// The time the program spent on its own work: in the calls it starts with, as each call
    /// is measured without its timing. Taking [`Profile::timing`], a guess, off the whole time
    /// can take off more than there is.
    pub fn work(&self) -> u64 {
        let calls: u64 = self
            .roots()
            .iter()
            .map(|&root| self.nodes[root].total)
            .sum();
        match calls {
            0 => self.whole.saturating_sub(self.timing),
            calls => calls,
        }
    }

    /// How long a frame took, on average: if the program showed two or more.
    pub fn frame_time(&self) -> Option<u64> {
        (self.frames >= 2).then(|| self.frames_took / (self.frames - 1))
    }

    /// Each node's children, by node.
    pub fn children(&self) -> Vec<Vec<usize>> {
        let mut children = vec![Vec::new(); self.nodes.len()];
        for (i, node) in self.nodes.iter().enumerate() {
            if let Some(parent) = node.parent {
                children[parent].push(i);
            }
        }
        children
    }

    /// The calls the program starts with: the roots of the call tree.
    pub fn roots(&self) -> Vec<usize> {
        (0..self.nodes.len())
            .filter(|&i| self.nodes[i].parent.is_none())
            .collect()
    }

    /// The call tree as folded stacks, `main;draw;quad 1234` for the time in `quad` itself
    /// called that way, in microseconds: what flame graph tools read.
    pub fn folded(&self) -> String {
        let mut paths: Vec<String> = Vec::with_capacity(self.nodes.len());
        let mut out = String::new();
        for node in &self.nodes {
            let name = &self.functions[node.function].name;
            let path = match node.parent {
                Some(parent) => format!("{};{name}", paths[parent]),
                None => name.clone(),
            };
            let micros = node.own / 1000;
            if micros > 0 {
                out.push_str(&format!("{path} {micros}\n"));
            }
            paths.push(path);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_folds() {
        let text = "whole\t5000000\t1000\ntrace\t/tmp/profile.json\nframes\t5\t4000000\n\
                    site\t1\t1000000\t5000000\tmain\tmain.som:1\n\
                    site\t3\t4000000\t4000000\tdraw\tmain.som:9\n\
                    node\t0\t0\t1\t1000000\t5000000\n\
                    node\t1\t1\t3\t4000000\t4000000\n\
                    gpu\t2\t300\t2048\t3\t3072\tpixel\tfragment\tmain.som:20\n\
                    count\t2048\tfn shade main.som:20\n\
                    count\t9000\tloop Map::get<u32, f32> map.som:7\n";
        let profile = Profile::parse(text).unwrap();
        assert_eq!(profile.work(), 5000000);
        assert_eq!(profile.frame_time(), Some(1000000));
        assert_eq!(profile.roots(), vec![0]);
        assert_eq!(profile.children()[0], vec![1]);
        assert_eq!(profile.passes[0].name, "main.som:20");
        assert_eq!(profile.passes[0].threads, 2048);
        assert_eq!(
            (profile.passes[0].ran, profile.passes[0].all_threads),
            (3, 3072)
        );
        assert_eq!(profile.passes[0].each, "pixel");
        assert_eq!(profile.passes[0].stage, "fragment");
        let tallies = &profile.passes[0].tallies;
        assert!(!tallies[0].looped && tallies[0].function == "shade" && tallies[0].count == 2048);
        assert!(
            tallies[1].looped
                && tallies[1].function == "Map::get<u32, f32>"
                && tallies[1].place == "map.som:7"
        );
        assert_eq!(profile.folded(), "main 1000\nmain;draw 4000\n");
    }

    #[test]
    fn refuses_a_child_before_its_parent() {
        let text = "site\t1\t1\t1\tsom\tf\tf.som:1\nnode\t2\t0\t1\t1\t1\n";
        assert!(Profile::parse(text).is_none());
    }
}
