//! While a program is built: each pass as it goes, in a box drawn again as it changes, with how
//! long each took the last few builds, how far along it is (as the pass says, in
//! `som_base::progress`, or as long as it's taken of how long it usually takes), and about how
//! long the rest takes.
//! Then, gone, for a line saying how long it all took, and usually takes: the box stays too if
//! it took much longer than usual, to see what did.
//!
//! ```text
//!   ╭─ building chip8 ───────────────────────────────────────╮
//!   │ ✓ libraries        131 ms                     Ø 128 ms │
//!   │ ✓ wgpu             1.3 s                      Ø 1.2 s  │
//!   │ ⠹ borrowcheck      0.4 s   ███████▌░░░░░░      ~0.6 s  │
//!   │ · C                                            ~0.9 s  │
//!   ╰─ 2.1 s of about 3.8 s ─────────────────────────────────╯
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use som_base::diagnostics::{GREEN, TEAL};
use som_driver::timings::{self, Event};
use som_term::live::Live;
use som_term::style::{dim, paint, surface};
use som_term::text::time;

/// Builds over sooner than this aren't shown going.
const SHOWN_AFTER: Duration = Duration::from_millis(250);
/// The builds a pass's usual time is of.
const REMEMBERED: usize = 10;
/// Longer than usual by this much, and by `SLOWER_BY` at least, a build shows what took long.
const SLOWER: f64 = 1.5;
const SLOWER_BY: Duration = Duration::from_secs(1);
const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
const NAME_WIDTH: usize = 16;
const BAR_WIDTH: usize = 16;

/// A pass, by the library it's of, if it's one's, and its step: `(Some("wgpu"), "check")`.
type Key = (Option<String>, String);

/// The build going on, if one is.
static BUILD: Mutex<Option<Build>> = Mutex::new(None);

struct Build {
    state: Arc<Mutex<State>>,
    live: Option<Live>,
    history: PathBuf,
}

struct State {
    title: String,
    started: Instant,
    /// Each pass, as it ran last time, then as it runs this time, in the order they start.
    passes: Vec<Pass>,
    /// How long each took the last few builds, in nanoseconds.
    before: HashMap<Key, Vec<u64>>,
}

struct Pass {
    key: Key,
    /// When it started this time, if it's running.
    since: Option<Instant>,
    /// How long it took this time, so far, and whether it ran at all.
    took: Duration,
    ran: bool,
}

/// How long a build took, and usually takes.
pub struct Took {
    pub took: Duration,
    pub usual: Option<Duration>,
    /// How long each pass took, if it took much longer than usual.
    pub passes: Option<String>,
}

impl Took {
    /// ` in 3.8 s (usually 3.6 s)`.
    pub fn said(&self) -> String {
        let usual = match self.usual {
            Some(usual) => format!(" (usually {})", time(usual.as_nanos() as u64)),
            None => String::new(),
        };
        format!(" in {}{usual}", time(self.took.as_nanos() as u64))
    }
}

/// Shows the passes of building what's at `output` from now on, under `title`, `building chip8`:
/// and how long they took before, saved beside it.
pub fn start(title: String, output: &Path) {
    let history = output.with_extension("passes");
    let before = read(&history);
    let mut passes: Vec<Pass> = Vec::new();
    for key in order(&history) {
        passes.push(Pass { key, since: None, took: Duration::ZERO, ran: false });
    }
    let state = Arc::new(Mutex::new(State { title, started: Instant::now(), passes, before }));
    let told = state.clone();
    timings::listen(Some(Box::new(move |event| {
        told.lock().unwrap_or_else(|e| e.into_inner()).on(event);
    })));
    let drawn = state.clone();
    let live = Live::start(SHOWN_AFTER, move || {
        drawn.lock().unwrap_or_else(|e| e.into_inner()).draw(som_term::terminal_width())
    });
    *BUILD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Build { state, live: Some(live), history });
}

/// Stops showing the build going, for what's said about it to be seen: its errors. It's still
/// timed.
pub fn hide() {
    if let Some(build) = BUILD.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
        && let Some(live) = build.live.take()
    {
        live.stop();
    }
}

/// The build's done: how long it took, if it worked, which is remembered for the next.
pub fn finish(worked: bool) -> Option<Took> {
    let build = BUILD.lock().unwrap_or_else(|e| e.into_inner()).take()?;
    timings::listen(None);
    if let Some(live) = build.live {
        live.stop();
    }
    if !worked {
        return None;
    }
    let state = build.state.lock().unwrap_or_else(|e| e.into_inner());
    let took = state.started.elapsed();
    let ran: Vec<&Pass> = state.passes.iter().filter(|p| p.ran).collect();
    let usual = (ran.iter())
        .map(|p| state.usual(&p.key))
        .collect::<Option<Vec<Duration>>>()
        .map(|usual| usual.into_iter().sum::<Duration>())
        .filter(|usual| !usual.is_zero());
    let slower = usual.is_some_and(|usual| {
        took.as_secs_f64() > usual.as_secs_f64() * SLOWER && took > usual + SLOWER_BY
    });
    let passes = slower.then(|| state.draw(som_term::terminal_width()));
    let _ = write(&build.history, &state);
    Some(Took { took, usual, passes })
}

impl State {
    fn on(&mut self, event: Event) {
        let (pass, took) = match event {
            Event::Started(pass) => (pass, None),
            Event::Finished(pass, took) => (pass, Some(took)),
        };
        let key = (pass.group.map(str::to_string), pass.step.to_string());
        let at = match self.passes.iter().position(|p| p.key == key) {
            Some(at) => at,
            None => {
                self.passes.push(Pass { key, since: None, took: Duration::ZERO, ran: false });
                self.passes.len() - 1
            }
        };
        let pass = &mut self.passes[at];
        match took {
            None => {
                pass.since = Some(Instant::now());
                pass.ran = true;
            }
            Some(took) => {
                pass.since = None;
                pass.took += took;
            }
        }
    }

    /// How long `key` usually takes, if it's run before.
    fn usual(&self, key: &Key) -> Option<Duration> {
        let before = self.before.get(key).filter(|b| !b.is_empty())?;
        Some(Duration::from_nanos(before.iter().sum::<u64>() / before.len() as u64))
    }

    /// The box: a line for each library, and each pass of the program's.
    fn draw(&self, width: Option<usize>) -> String {
        // Each library's passes are one line.
        let mut units: Vec<(String, Vec<&Pass>)> = Vec::new();
        for pass in &self.passes {
            let name = pass.key.0.clone().unwrap_or_else(|| pass.key.1.clone());
            match units.iter_mut().find(|(n, _)| *n == name) {
                Some((_, passes)) => passes.push(pass),
                None => units.push((name, vec![pass])),
            }
        }
        let started = |passes: &[&Pass]| passes.iter().any(|p| p.ran);
        let spinner = SPINNER[(self.started.elapsed().as_millis() / 80) as usize % SPINNER.len()];
        let mut lines = Vec::new();
        let mut left = Duration::ZERO;
        for (i, (name, passes)) in units.iter().enumerate() {
            let after = units[i + 1..].iter().any(|(_, after)| started(after));
            // Not needed this time, as what came after it has started without it.
            if !started(passes) && after {
                continue;
            }
            let running = passes.iter().find(|p| p.since.is_some());
            let took: Duration = (passes.iter())
                .map(|p| p.took + p.since.map_or(Duration::ZERO, |since| since.elapsed()))
                .sum();
            // Of what it runs this time, once it's started: a library saved is only read. Not
            // known if any of that hasn't run before.
            let usual: Option<Duration> = (passes.iter())
                .filter(|p| p.ran || !started(passes))
                .map(|p| self.usual(&p.key))
                .sum::<Option<Duration>>()
                .filter(|usual| !usual.is_zero());
            // Done once anything after it has started, or it's all run.
            let done = running.is_none()
                && started(passes)
                && (after || passes.iter().all(|p| p.ran));
            let (mark, step) = match (running, done) {
                (Some(pass), _) => (
                    paint(spinner, TEAL),
                    match pass.key.0 {
                        Some(_) => dim(&pass.key.1),
                        None => String::new(),
                    },
                ),
                (None, true) => (paint("✓", GREEN), String::new()),
                (None, false) => (surface("·"), String::new()),
            };
            // How far along it is: as its pass says, the work it's done of what there is; or by
            // how long it's taken of how long it usually takes.
            let said = running.and(som_base::progress::now()).filter(|&(done, _)| done > 0);
            let share = match (running, said, usual) {
                (None, ..) => None,
                (Some(_), Some((done, of)), _) => Some(done as f64 / of as f64),
                (Some(_), None, Some(usual)) => {
                    Some((took.as_secs_f64() / usual.as_secs_f64().max(1e-9)).min(1.0))
                }
                (Some(_), None, None) => None,
            };
            if !done {
                // What's left of it: at the pace it's going, if it says how far along it is.
                left += match (said, usual) {
                    (Some((done, of)), _) => took.mul_f64((of - done) as f64 / done as f64),
                    (None, Some(usual)) => usual.saturating_sub(took),
                    (None, None) => Duration::ZERO,
                };
            }
            let shown_took = match started(passes) {
                true => time(took.as_nanos() as u64),
                false => String::new(),
            };
            let bar = match share {
                // All of it grey, as the profile's are, so where it ends shows; what's done over it.
                Some(share) => som_term::bar(1.0, share, BAR_WIDTH, TEAL),
                None => " ".repeat(BAR_WIDTH),
            };
            let usual = match (usual, done) {
                (Some(usual), true) => dim(format!("Ø {}", time(usual.as_nanos() as u64))),
                (Some(usual), false) => format!("~{}", time(usual.as_nanos() as u64)),
                (None, _) => String::new(),
            };
            let named = format!("{name} {step}");
            let pad = NAME_WIDTH.saturating_sub(som_term::text::width(&named));
            lines.push(format!(
                "{mark} {named}{}  {shown_took:>8}  {bar}  {}{usual}",
                " ".repeat(pad),
                " ".repeat(12usize.saturating_sub(som_term::text::width(&usual))),
            ));
        }
        let took = self.started.elapsed();
        let footer = match left.is_zero() {
            true => time(took.as_nanos() as u64),
            false => format!("{} of about {}", time(took.as_nanos() as u64), time((took + left).as_nanos() as u64)),
        };
        som_term::table::boxed(&self.title, &[lines], &footer, width.map(|width| width.min(80)))
    }
}

/// The passes in the order they ran last time.
fn order(history: &Path) -> Vec<Key> {
    let text = std::fs::read_to_string(history).unwrap_or_default();
    text.lines().filter_map(|line| parse(line).map(|(key, _)| key)).collect()
}

fn read(history: &Path) -> HashMap<Key, Vec<u64>> {
    let text = std::fs::read_to_string(history).unwrap_or_default();
    text.lines().filter_map(parse).collect()
}

/// `wgpu\tcheck\t615600000 598000000`, or `\ttypecheck\t…` for the program's own.
fn parse(line: &str) -> Option<(Key, Vec<u64>)> {
    let mut fields = line.split('\t');
    let group = fields.next()?;
    let step = fields.next()?.to_string();
    let took = fields.next()?.split(' ').filter_map(|n| n.parse().ok()).collect();
    let group = (!group.is_empty()).then(|| group.to_string());
    Some(((group, step), took))
}

/// What ran this time, in the order it ran, with how long it took and took the times before:
/// what didn't run isn't kept, as it wasn't needed.
fn write(history: &Path, state: &State) -> std::io::Result<()> {
    let mut text = String::new();
    for pass in state.passes.iter().filter(|p| p.ran) {
        let mut took = vec![pass.took.as_nanos() as u64];
        took.extend(state.before.get(&pass.key).into_iter().flatten().take(REMEMBERED - 1));
        let took: Vec<String> = took.iter().map(u64::to_string).collect();
        text += &format!("{}\t{}\t{}\n", pass.key.0.as_deref().unwrap_or(""), pass.key.1, took.join(" "));
    }
    std::fs::write(history, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_reads_back() {
        let (key, took) = parse("wgpu\tcheck\t3 1 2").unwrap();
        assert_eq!(key, (Some("wgpu".to_string()), "check".to_string()));
        assert_eq!(took, [3, 1, 2]);
        let (key, _) = parse("\ttypecheck\t5").unwrap();
        assert_eq!(key, (None, "typecheck".to_string()));
    }

    #[test]
    fn libraries_are_a_line_each() {
        let mut state = State {
            title: "building x".into(),
            started: Instant::now(),
            passes: Vec::new(),
            before: HashMap::from([
                ((Some("wgpu".into()), "load".into()), vec![300_000_000]),
                ((Some("wgpu".into()), "check".into()), vec![1_700_000_000]),
            ]),
        };
        let wgpu = |step| timings::Pass { group: Some("wgpu"), step };
        state.on(Event::Started(wgpu("load")));
        state.on(Event::Finished(wgpu("load"), Duration::from_millis(300)));
        state.on(Event::Started(wgpu("check")));
        let text = som_term::text::strip_ansi(&state.draw(None));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[1].contains("wgpu check") && lines[1].contains("~2.0 s"), "{text}");
        assert!(lines[2].contains("of about"), "{text}");
    }
}
