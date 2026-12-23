//! While a program is built: each pass as it goes, in a box drawn again as it changes, with how
//! long each took the last few builds, how far along it is (as the pass says, in
//! `som_base::progress`, or as long as it's taken of how long it usually takes), and about how
//! long the rest takes.
//! Then, gone, for a line saying how long it all took, and usually takes: the box stays too if
//! it took much longer than usual, to see what did.
//!
//! The passes are in groups, a line each, in the order the build goes through them (`GROUPS`).
//! The group of the pass that started last is open: what's going on, beside the rest of its
//! group. Every other group is a line. Once the build's done, only a group that took much longer
//! than usual is open: which package, or which of its passes, it was.
//!
//! ```text
//! ╭─ building chip8 ───────────────────────────────────────╮
//! │ ✓ packages         1.4 s                      Ø 1.3 s  │
//! │ ✓ check            219 ms                     Ø 236 ms │
//! │ ⠹ lower            0.9 s   ███████▌░░░░░░      ~1.2 s  │
//! │   ✓ lower          0.5 s                      Ø 0.5 s  │
//! │   ⠹ borrowcheck    0.4 s   ███████▌░░░░░░      ~0.6 s  │
//! │   · comptime                                   ~0.1 s  │
//! │ · binary                                       ~0.9 s  │
//! ╰─ 2.1 s of about 3.8 s ─────────────────────────────────╯
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use som_base::diagnostics::{GREEN, TEAL};
use som_driver::timings::{self, Event};
use som_term::live::Live;
use som_term::style::{dim, paint, surface};
use som_term::table::{Align, Cell, Column, Table};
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
/// A group that took this much longer than usual, and `EXPANDED_BY` at least, shows what's in it.
const EXPANDED_BY: Duration = Duration::from_millis(100);

/// The groups of the program's own passes, in the order the build goes through them, each with
/// its passes in theirs. Every package's passes are in `packages`, a line for each package, and
/// the C compiler's in `binary`; a pass in none of them is a group of its own, after these.
const GROUPS: &[(&str, &[&str])] = &[
    ("fetch", &["fetch"]),
    (EXTERN, &[]),
    (PACKAGES, &["dependencies"]),
    ("check", &["parse", "c libraries", "c headers", "resolve", "typecheck", "prove"]),
    ("lower", &["lower", "borrowcheck", "comptime"]),
    ("shaders", &["shaders"]),
    ("optimize", &["optimize"]),
    (BINARY, &[WRITE, "compile"]),
];
const PACKAGES: &str = "packages";
/// The extern libraries' group: a line for each, with its `clone`, `patch` and `build` beside it.
const EXTERN: &str = "extern";
/// The C compiler's passes' group, as `som_driver` names it, and as it's shown: what it makes.
const C: &str = "C";
const BINARY: &str = "binary";
/// Its `emit`, as it's shown: the program written out, for the C compiler.
const WRITE: &str = "write";

/// A pass, by the package it's of, if it's one's, and its step: `(Some("wgpu"), "check")`.
type Key = (Option<String>, String);

/// The group `key` is shown in, and its line there: `("packages", "wgpu")` for every pass of
/// `wgpu`, `("lower", "borrowcheck")`.
fn placed(key: &Key) -> (String, String) {
    match &key.0 {
        Some(group) if group == C => {
            let step = if key.1 == "emit" { WRITE } else { key.1.as_str() };
            (BINARY.to_string(), step.to_string())
        }
        Some(library) if library.starts_with(timings::EXTERN) => {
            (EXTERN.to_string(), library[timings::EXTERN.len()..].to_string())
        }
        Some(package) => (PACKAGES.to_string(), package.clone()),
        None => {
            let group = GROUPS.iter().find(|(_, steps)| steps.contains(&key.1.as_str()));
            (group.map_or_else(|| key.1.clone(), |(name, _)| name.to_string()), key.1.clone())
        }
    }
}

/// Where group `name` is in `GROUPS`, or after all of them.
fn group_rank(name: &str) -> usize {
    GROUPS.iter().position(|(group, _)| *group == name).unwrap_or(GROUPS.len())
}

/// Where line `name` of group `group` is among its others: the passes in the order `GROUPS` has
/// them, then the packages (each after `dependencies`) in the order they ran.
fn line_rank(group: &str, name: &str) -> usize {
    let steps = GROUPS.iter().find(|(g, _)| *g == group).map_or(&[][..], |(_, steps)| *steps);
    steps.iter().position(|step| *step == name).unwrap_or(steps.len())
}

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
    /// The group of the pass that started last: the one open, its passes beside the one going on,
    /// until another starts. Not every group as it runs, which would close in the gaps between.
    open: Option<String>,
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
    let state = Arc::new(Mutex::new(State { title, started: Instant::now(), passes, before, open: None }));
    let told = state.clone();
    timings::listen(Some(Box::new(move |event| {
        told.lock().unwrap_or_else(|e| e.into_inner()).on(event);
    })));
    let live = live_box(&state);
    *BUILD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Build { state, live: Some(live), history });
}

/// The box of `state`, drawn as it changes from a moment from now, if the build's still going.
fn live_box(state: &Arc<Mutex<State>>) -> Live {
    let drawn = state.clone();
    Live::start(SHOWN_AFTER, move || {
        drawn.lock().unwrap_or_else(|e| e.into_inner()).draw(som_term::terminal_width())
    })
}

/// Stops showing the build going, for what's said about it to be seen: its warnings, or its
/// errors. It's still timed, and `show` shows it again, under them.
pub fn hide() {
    if let Some(build) = BUILD.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
        && let Some(live) = build.live.take()
    {
        live.stop();
    }
}

/// Shows the build going again, after `hide`: under what was said meanwhile, so a build that goes
/// on after its warnings still shows how far along it is.
pub fn show() {
    if let Some(build) = BUILD.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
        && build.live.is_none()
    {
        build.live = Some(live_box(&build.state));
    }
}

/// Leaves out of how long the build took the time it waited for an answer.
pub fn waited(waited: Duration) {
    if let Some(build) = BUILD.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        build.state.lock().unwrap_or_else(|e| e.into_inner()).started += waited;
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
    let mut state = build.state.lock().unwrap_or_else(|e| e.into_inner());
    // Afterwards only what took long is open.
    state.open = None;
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
        if took.is_none() {
            self.open = Some(placed(&key).0);
        }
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

    /// The box: a line for each group of passes, and under one that's running, or took much
    /// longer than usual, a line for each of its passes (or packages).
    fn draw(&self, width: Option<usize>) -> String {
        let mut groups: Vec<(String, Vec<(String, Vec<&Pass>)>)> = Vec::new();
        for pass in &self.passes {
            let (group, line) = placed(&pass.key);
            let at = match groups.iter().position(|(g, _)| *g == group) {
                Some(at) => at,
                None => {
                    groups.push((group, Vec::new()));
                    groups.len() - 1
                }
            };
            let lines = &mut groups[at].1;
            match lines.iter_mut().find(|(n, _)| *n == line) {
                Some((_, passes)) => passes.push(pass),
                None => lines.push((line, vec![pass])),
            }
        }
        // In the order the build goes through them, whatever order they ran in last time.
        groups.sort_by_key(|(group, _)| group_rank(group));
        for (group, lines) in &mut groups {
            lines.sort_by_key(|(name, _)| line_rank(group, name));
        }

        let started = |passes: &[&Pass]| passes.iter().any(|p| p.ran);
        let spinner = SPINNER[(self.started.elapsed().as_millis() / 80) as usize % SPINNER.len()];

        let mut rows = Vec::new();
        let mut left = Duration::ZERO;
        for (i, (group, lines)) in groups.iter().enumerate() {
            let after_group = groups[i + 1..].iter().any(|(_, lines)| lines.iter().any(|(_, p)| started(p)));
            let all: Vec<&Pass> = lines.iter().flat_map(|(_, passes)| passes.iter().copied()).collect();
            // Not needed this time, as what came after it has started without it.
            if !started(&all) && after_group {
                continue;
            }
            let mut shown_lines = Vec::new();
            for (j, (name, passes)) in lines.iter().enumerate() {
                let after = after_group || lines[j + 1..].iter().any(|(_, p)| started(p));
                if !started(passes) && after {
                    continue;
                }
                let line = self.line(passes, after, true);
                left += line.left;
                shown_lines.push((name, line));
            }
            // A group of one pass of its own name is that pass, how far along it says it is too.
            let alone = lines.len() == 1 && lines[0].0 == *group;
            let whole = self.line(&all, after_group, alone);
            let slower = whole.done
                && whole.usual.is_some_and(|usual| {
                    whole.took.as_secs_f64() > usual.as_secs_f64() * SLOWER && whole.took > usual + EXPANDED_BY
                });
            rows.push(row(group, "", &whole, spinner, false));
            let active = self.open.as_deref() == Some(group.as_str());
            if !alone && (active || slower) {
                for (name, line) in &shown_lines {
                    // A package's pass, while it runs: `wgpu check`.
                    let step = match line.running {
                        Some(pass) if pass.key.1 != **name => pass.key.1.as_str(),
                        _ => "",
                    };
                    rows.push(row(name, step, line, spinner, true));
                }
            }
        }
        let took = self.started.elapsed();
        let footer = match left.is_zero() {
            true => time(took.as_nanos() as u64),
            false => format!("{} of about {}", time(took.as_nanos() as u64), time((took + left).as_nanos() as u64)),
        };
        let table = Table { title: String::new(), columns: columns(width), rows };
        som_term::table::boxed(&self.title, &[som_term::table::rows(&table, width)], &footer, width)
    }

    /// How `passes` are going: done once anything `after` them has started, or they've all run.
    /// How far along the one running is, as it says, if `said` (only right for a line of its own).
    fn line<'p>(&self, passes: &[&'p Pass], after: bool, said: bool) -> Line<'p> {
        let started = passes.iter().any(|p| p.ran);
        let running = passes.iter().find(|p| p.since.is_some()).copied();
        let took: Duration = (passes.iter())
            .map(|p| p.took + p.since.map_or(Duration::ZERO, |since| since.elapsed()))
            .sum();
        // Of what it runs this time, once it's started: a package saved is only read. Not
        // known if any of that hasn't run before.
        let usual: Option<Duration> = (passes.iter())
            .filter(|p| p.ran || !started)
            .map(|p| self.usual(&p.key))
            .sum::<Option<Duration>>()
            .filter(|usual| !usual.is_zero());
        let done = running.is_none() && started && (after || passes.iter().all(|p| p.ran));
        // How far along it is: as its pass says, the work it's done of what there is; or by
        // how long it's taken of how long it usually takes.
        let said = running.and(said.then(som_base::progress::now).flatten()).filter(|&(done, _)| done > 0);
        let share = match (running, said, usual) {
            (None, ..) => None,
            (Some(_), Some((done, of)), _) => Some(done as f64 / of as f64),
            (Some(_), None, Some(usual)) => Some((took.as_secs_f64() / usual.as_secs_f64().max(1e-9)).min(1.0)),
            (Some(_), None, None) => None,
        };
        // What's left of it: at the pace it's going, if it says how far along it is.
        let left = match (done, said, usual) {
            (true, ..) => Duration::ZERO,
            (false, Some((done, of)), _) => took.mul_f64((of - done) as f64 / done as f64),
            (false, None, Some(usual)) => usual.saturating_sub(took),
            (false, None, None) => Duration::ZERO,
        };
        Line { started, running, took, usual, done, share, left }
    }
}

/// How a line's passes are going, as `State::line` works it out.
struct Line<'p> {
    started: bool,
    running: Option<&'p Pass>,
    took: Duration,
    usual: Option<Duration>,
    done: bool,
    /// How far along it is, while it runs, if that's known.
    share: Option<f64>,
    /// About how long the rest of it takes.
    left: Duration,
}

/// The box's borders, beside its lines.
const BOX_EDGES: usize = 4;
/// How wide how long it took, and how long it usually takes, are at least.
const TOOK_WIDTH: usize = 8;
const USUAL_WIDTH: usize = 12;

/// The box's columns, laid out as the profile's tables are: each as wide as what's in it, and the
/// bar as wide as what's left of `width`, the terminal's, if it's known. How long each usually
/// takes only where the rest fits beside it: the names and how long they took always do.
fn columns(width: Option<usize>) -> Vec<Column> {
    let mut columns = vec![
        // The mark, and the name, under its group's further in.
        Column::new("name", "", Align::Left).min(2 + NAME_WIDTH),
        Column::new("took", "", Align::Right).min(TOOK_WIDTH),
        Column::new("bar", "", Align::Left).grows(0, width.unwrap_or(BAR_WIDTH), 1),
    ];
    let inner = width.map(|width| width.saturating_sub(BOX_EDGES));
    if inner.is_none_or(|inner| inner >= 2 + NAME_WIDTH + 2 + TOOK_WIDTH + 2 + USUAL_WIDTH) {
        columns.push(Column::new("usual", "", Align::Right).min(USUAL_WIDTH));
    }
    columns
}

/// Line `name` of the box, `step` beside it, under its group's if `inner`: a cell for each of
/// `columns`.
fn row(name: &str, step: &str, line: &Line, spinner: &str, inner: bool) -> Vec<Cell> {
    let mark = match (line.running, line.done) {
        (Some(_), _) => paint(spinner, TEAL),
        (None, true) => paint("✓", GREEN),
        (None, false) => surface("·"),
    };
    let named = match step.is_empty() {
        true => name.to_string(),
        false => format!("{name} {}", dim(step)),
    };
    let indent = if inner { "  " } else { "" };
    let took = match line.started {
        true => time(line.took.as_nanos() as u64),
        false => String::new(),
    };
    let bar = match line.share {
        // All of it grey, as the profile's are, so where it ends shows; what's done over it.
        Some(share) => Cell::fit(usize::MAX, move |width| som_term::bar(1.0, share, width, TEAL)),
        None => Cell::text(""),
    };
    let usual = match (line.usual, line.done) {
        (Some(usual), true) => dim(format!("Ø {}", time(usual.as_nanos() as u64))),
        (Some(usual), false) => format!("~{}", time(usual.as_nanos() as u64)),
        (None, _) => String::new(),
    };
    vec![Cell::text(format!("{indent}{mark} {named}")), Cell::text(took), bar, Cell::text(usual)]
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

    /// A build whose passes took `before`, in that order, the last time: listed to begin with, as
    /// `start` lists them.
    fn state(before: &[(Option<&str>, &str, u64)]) -> State {
        let key = |group: Option<&str>, step: &str| (group.map(str::to_string), step.to_string());
        State {
            title: "building x".into(),
            started: Instant::now(),
            passes: (before.iter())
                .map(|&(group, step, _)| Pass { key: key(group, step), since: None, took: Duration::ZERO, ran: false })
                .collect(),
            open: None,
            before: (before.iter()).map(|&(group, step, ms)| (key(group, step), vec![ms * 1_000_000])).collect(),
        }
    }

    /// `step` of the program's own, run for `ms`.
    fn ran(state: &mut State, group: Option<&'static str>, step: &'static str, ms: u64) {
        state.on(Event::Started(timings::Pass { group, step }));
        state.on(Event::Finished(timings::Pass { group, step }, Duration::from_millis(ms)));
    }

    fn drawn(state: &State) -> Vec<String> {
        let text = som_term::text::strip_ansi(&state.draw(None));
        text.lines().map(str::to_string).collect()
    }

    #[test]
    fn a_running_package_shows_under_the_packages() {
        let mut state = state(&[(Some("wgpu"), "load", 300), (Some("wgpu"), "check", 1_700)]);
        ran(&mut state, Some("wgpu"), "load", 300);
        state.on(Event::Started(timings::Pass { group: Some("wgpu"), step: "check" }));
        let lines = drawn(&state);
        assert_eq!(lines.len(), 4, "{lines:#?}");
        assert!(lines[1].contains("packages") && lines[1].contains("~2.0 s"), "{lines:#?}");
        assert!(lines[2].contains("wgpu check"), "{lines:#?}");
        assert!(lines[3].contains("of about"), "{lines:#?}");
    }

    #[test]
    fn a_group_done_as_quickly_as_usual_is_one_line_once_the_next_starts() {
        let mut state = state(&[(None, "lower", 400), (None, "borrowcheck", 100), (None, "shaders", 50)]);
        ran(&mut state, None, "lower", 400);
        ran(&mut state, None, "borrowcheck", 100);
        state.on(Event::Started(timings::Pass { group: None, step: "shaders" }));
        let lines = drawn(&state);
        assert_eq!(lines.len(), 4, "{lines:#?}");
        assert!(lines[1].contains("✓ lower") && lines[1].contains("500 ms"), "{lines:#?}");
        assert!(lines[2].contains("shaders"), "{lines:#?}");
    }

    #[test]
    fn the_group_of_the_pass_that_started_last_is_open_between_its_passes() {
        // Nothing runs between `lower` and `borrowcheck`: the group stays as it is, not closing.
        let mut state = state(&[(None, "lower", 400), (None, "borrowcheck", 100)]);
        ran(&mut state, None, "lower", 400);
        let lines = drawn(&state);
        // Not done yet, with `borrowcheck` to come: open, its first pass done.
        assert!(lines[1].contains("· lower") && lines[2].contains("✓ lower"), "{lines:#?}");
        assert!(lines[3].contains("· borrowcheck"), "{lines:#?}");
    }

    #[test]
    fn a_group_much_slower_than_usual_shows_what_took_long() {
        let mut state = state(&[(None, "lower", 400), (None, "borrowcheck", 100)]);
        ran(&mut state, None, "lower", 1_400);
        ran(&mut state, None, "borrowcheck", 100);
        ran(&mut state, None, "shaders", 10);
        let lines = drawn(&state);
        let at = lines.iter().position(|l| l.contains("✓ lower")).expect("the group");
        assert!(lines[at + 1].contains("lower") && lines[at + 1].contains("1.4 s"), "{lines:#?}");
        assert!(lines[at + 2].contains("borrowcheck"), "{lines:#?}");
    }

    #[test]
    fn the_groups_are_in_the_order_the_build_goes_through_them() {
        // In whatever order they ran last time.
        let mut state = state(&[]);
        ran(&mut state, Some("C"), "emit", 10);
        ran(&mut state, None, "lower", 10);
        ran(&mut state, None, "parse", 10);
        ran(&mut state, Some("wgpu"), "check", 10);
        let names: Vec<String> = (drawn(&state).iter())
            // The groups' lines: not those under one, further in.
            .filter_map(|l| l.strip_prefix("│ ✓ ").and_then(|r| r.split_whitespace().next()).map(str::to_string))
            .collect();
        assert_eq!(names, ["packages", "check", "lower", "binary"]);
    }

    #[test]
    fn a_narrow_terminal_shrinks_the_bar_then_drops_the_usual_time() {
        let mut state = state(&[(None, "lower", 400)]);
        ran(&mut state, None, "lower", 500);
        let drawn_in = |width| -> Vec<String> {
            let text = som_term::text::strip_ansi(&state.draw(Some(width)));
            text.lines().map(str::to_string).collect()
        };
        for width in [30, 40, 50, 60, 80, 120] {
            for line in drawn_in(width) {
                assert!(som_term::text::width(&line) <= width, "{width}: {line:?}");
            }
        }
        let lower = |width| drawn_in(width).into_iter().find(|l| l.contains("lower")).unwrap();
        assert!(lower(80).contains("500 ms") && lower(80).contains("Ø 400 ms"), "{}", lower(80));
        assert!(lower(56).contains("500 ms") && lower(56).contains("Ø 400 ms"), "{}", lower(56));
        assert!(lower(40).contains("500 ms") && !lower(40).contains("Ø"), "{}", lower(40));
    }

    #[test]
    fn the_box_is_as_wide_as_the_terminal_and_the_bar_takes_what_is_left() {
        let mut state = state(&[(None, "lower", 400)]);
        state.on(Event::Started(timings::Pass { group: None, step: "lower" }));
        let bar_in = |width| -> usize {
            let text = som_term::text::strip_ansi(&state.draw(Some(width)));
            for line in text.lines() {
                assert_eq!(som_term::text::width(line), width, "{line:?}");
            }
            let running = text.lines().find(|l| l.contains("lower")).unwrap().to_string();
            running.chars().filter(|c| "░▏▎▍▌▋▊▉█".contains(*c)).count()
        };
        assert!(bar_in(160) > bar_in(100) + 50, "{} and {}", bar_in(160), bar_in(100));
    }
}
