//! `som run --profile`: what the program measured, shown as diagnostics are, in their colours.
//! The functions that took longest by their own time, the call tree with each call's share of
//! the program, and the GPU's passes; with a flame graph of it beside the trace.

use owo_colors::OwoColorize;
use som_base::diagnostics::{
    GREEN, PEACH, RED, Rgb, SKY, SUBTEXT0, SURFACE2, TEAL, TEXT, YELLOW, strip_ansi,
};
use som_base::{message, msg};
use som_driver::Checked;
use som_driver::profile::{Function, Profile};
use std::fmt::Write;
use std::path::Path;

use crate::ui;

const GUTTER: &str = "  ";
/// The functions shown, and the calls of the tree.
const MOST_FUNCTIONS: usize = 25;
const MOST_CALLS: usize = 40;
/// Calls taking less of the program than this aren't in the tree.
const SMALLEST_CALL: f64 = 0.01;
/// How deep the tree is drawn: deeper calls are drawn as deep as this.
const DEEPEST: usize = 24;
const BAR_WIDTH: usize = 20;
/// The call tree's bars: wider, as its calls are told apart by less.
const TREE_WIDTH: usize = 32;
const LONGEST_NAME: usize = 40;
const FLAME_GRAPH_FILE: &str = "profile.svg";
/// Busy this much of the time, the GPU is what the program waits on.
const BUSY_GPU: f64 = 0.8;

/// Shows the profile at `path`, if the program wrote one, and draws its flame graph beside it.
/// `checked` is the program, whose lines its shaders are shown by.
pub fn show(path: &Path, checked: &Checked) {
    let Some(profile) = Profile::read(path) else {
        ui::error(msg![
            "the program didn't say what it measured: it ended before ",
            message::code("main"),
            " returned"
        ]);
        return;
    };
    let graph = path.with_file_name(FLAME_GRAPH_FILE);
    let graph = flame_graph(&profile, &graph).then_some(graph);
    let text = render(&profile, graph.as_deref(), &|at| source_line(checked, at));
    eprint!("{}", if ui::color() { text } else { strip_ansi(&text) });
}

/// `line` gives the line of the program at `main.som:12`, to show beside what's there.
fn render(profile: &Profile, graph: Option<&Path>, line: &dyn Fn(&str) -> Option<String>) -> String {
    let work = profile.work().max(1) as f64;
    let calls: u64 = profile.functions.iter().map(|f| f.calls).sum();
    let called = profile.functions.iter().filter(|f| f.calls > 0).count();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "\n{}: {} in all, {} calls of {} functions {}\n",
        "profiled".truecolor(GREEN.0, GREEN.1, GREEN.2).bold(),
        ms(profile.work()).color(TEXT).bold(),
        thousands(calls),
        called,
        dim(format!(
            "(timing them took about {} more)",
            ms(profile.whole.saturating_sub(profile.work()))
        )),
    );

    // The functions, by their own time.
    let mut functions: Vec<_> = profile.functions.iter().filter(|f| f.calls > 0).collect();
    functions.sort_by_key(|f| std::cmp::Reverse(f.own));
    let shown = functions.iter().take(MOST_FUNCTIONS);
    let names = name_width(shown.map(|f| unqualified(&f.name).chars().count()));
    let _ = writeln!(
        out,
        "{GUTTER}{}",
        dim(format!(
            "{:>10} {:>7}  {:BAR_WIDTH$}  {:>11}  {:names$}  ",
            "own", "", "", "calls", "function"
        ))
    );
    for f in functions.iter().take(MOST_FUNCTIONS) {
        let share = f.own as f64 / work;
        let _ = writeln!(
            out,
            "{GUTTER}{:>10} {}  {}  {:>11}  {}  {}",
            ms(f.own),
            percent(share),
            bar(share, share, BAR_WIDTH),
            thousands(f.calls),
            func(&f.name, names, heat(share)),
            place_of(f),
        );
    }
    if functions.len() > MOST_FUNCTIONS {
        let more = functions.len() - MOST_FUNCTIONS;
        let _ = writeln!(
            out,
            "{GUTTER}{}",
            dim(format!("{:>10} and {more} more", "…"))
        );
    }

    // The call tree, each call by its total time: the flame graph, on its side.
    let children = profile.children();
    let share = |node: usize| {
        let n = &profile.nodes[node];
        (n.total as f64 / work, n.own as f64 / work)
    };
    let shown = |&node: &usize| share(node).0 >= SMALLEST_CALL;
    // The calls shown, for the stack: the biggest comes off first, and the last says so.
    let stacked = |mut calls: Vec<usize>, prefix: &str| {
        calls.sort_by_key(|&node| profile.nodes[node].total);
        (calls.iter().enumerate())
            .map(|(i, &node)| (node, prefix.to_string(), i == 0))
            .collect::<Vec<_>>()
    };
    let (roots, small): (Vec<usize>, Vec<usize>) = profile.roots().into_iter().partition(shown);
    let mut hidden = small.len();
    let mut rows = Vec::new();
    let mut stack = stacked(roots, "");
    while let Some((node, prefix, last)) = stack.pop() {
        if rows.len() >= MOST_CALLS {
            hidden += 1;
            continue;
        }
        let depth = prefix.chars().count() / 3;
        let parent = profile.nodes[node].parent;
        let branch = match (parent, last) {
            (None, _) => "",
            (Some(_), true) => "└─ ",
            (Some(_), false) => "├─ ",
        };
        rows.push((node, format!("{prefix}{branch}")));
        let below = match (parent, depth >= DEEPEST) {
            (None, _) | (_, true) => prefix.clone(),
            (Some(_), false) => format!("{prefix}{}", if last { "   " } else { "│  " }),
        };
        let (next, small): (Vec<usize>, Vec<usize>) =
            children[node].iter().copied().partition(shown);
        hidden += small.len();
        stack.extend(stacked(next, &below));
    }
    let names = name_width(rows.iter().map(|(node, prefix)| {
        prefix.chars().count()
            + unqualified(&profile.functions[profile.nodes[*node].function].name).chars().count()
    }));
    if !rows.is_empty() {
        // What the bars' two parts are.
        let legend = format!(
            "{} {}  {} {}",
            paint("█", PEACH),
            dim("own"),
            surface("█"),
            dim("in what it calls")
        );
        let pad = TREE_WIDTH.saturating_sub(strip_ansi(&legend).chars().count());
        let _ = writeln!(
            out,
            "\n{GUTTER}{}  {legend}{}{}",
            dim(format!("{:>10} {:>7}", "total", "")),
            " ".repeat(pad),
            dim(format!("  {:>11}  {:names$}  ", "calls", "call tree")),
        );
    }
    for (node, prefix) in &rows {
        let n = &profile.nodes[*node];
        let f = &profile.functions[n.function];
        let (total, own) = share(*node);
        let width = names.saturating_sub(prefix.chars().count());
        let _ = writeln!(
            out,
            "{GUTTER}{:>10} {}  {}  {:>11}  {}{}  {}",
            ms(n.total),
            percent(total),
            bar(total, own, TREE_WIDTH),
            thousands(n.calls),
            surface(prefix),
            func(&f.name, width, heat(total)),
            place_of(f),
        );
    }
    if hidden > 0 {
        let _ = writeln!(
            out,
            "{GUTTER}{}",
            dim(format!(
                "{:>10} and {hidden} more calls, each under {}% of the time",
                "…",
                SMALLEST_CALL * 100.0
            ))
        );
    }

    // The GPU's passes, by the shader each ran, with the line it's written on.
    if !profile.passes.is_empty() {
        let mut passes: Vec<_> = profile.passes.iter().collect();
        passes.sort_by_key(|p| std::cmp::Reverse(p.total));
        let _ = writeln!(
            out,
            "\n{GUTTER}{}",
            dim(format!(
                "{:>10} {:>7}  {:BAR_WIDTH$}  {:>10}  {:>10}  {:>11}  shader",
                "gpu", "", "", "per pass", "per thread", "passes"
            ))
        );
        let places = name_width(passes.iter().map(|p| shader_place(&p.name).chars().count()));
        for p in &passes {
            let share = p.total as f64 / work;
            let per_thread = match p.threads {
                0 => dim(format!("{:>10}", "–")),
                threads => format!("{:>10}", nanoseconds(p.total as f64 / threads as f64)),
            };
            let at = shader_place(&p.name);
            let _ = writeln!(
                out,
                "{GUTTER}{:>10} {}  {}  {:>10}  {per_thread}  {:>11}  {}{}  {}",
                ms(p.total),
                percent(share),
                bar(share, share, BAR_WIDTH),
                ms(p.total / p.passes.max(1)),
                thousands(p.passes),
                place(at),
                " ".repeat(places.saturating_sub(at.chars().count())),
                line(at).unwrap_or_default(),
            );
        }
        // Whether the GPU is what the program waits on, or what waits.
        let busy: u64 = profile.passes.iter().map(|p| p.total).sum();
        let busy = busy as f64 / work;
        let shown = match busy * 100.0 {
            busy if busy < 1.0 => format!("{busy:.1}%"),
            busy => format!("{busy:.0}%"),
        };
        let verdict = match busy >= BUSY_GPU {
            true => format!("the GPU was busy {shown} of the time: its passes are what the program waits on"),
            false => format!(
                "the GPU was busy {shown} of the time: the program waits on the CPU, or on the screen \
                 showing a frame, more than on the GPU"
            ),
        };
        let _ = writeln!(out, "\n{GUTTER}{} {}", paint("┆", TEAL), dim(verdict));
    }

    out.push('\n');
    if let Some(graph) = graph {
        let _ = writeln!(
            out,
            "{GUTTER}{} {}",
            surface("┆"),
            file("flame graph", graph, "open it in a browser")
        );
    }
    if let Some(trace) = &profile.trace {
        let _ = writeln!(
            out,
            "{GUTTER}{} {}",
            surface("┆"),
            file("trace", trace, "open it in https://ui.perfetto.dev")
        );
    }
    out
}

/// Draws the call tree as a flame graph, to `path`.
fn flame_graph(profile: &Profile, path: &Path) -> bool {
    let folded = profile.folded();
    if folded.is_empty() {
        return false;
    }
    let mut options = inferno::flamegraph::Options::default();
    options.title = "som --profile".into();
    options.count_name = "µs".into();
    let Ok(file) = std::fs::File::create(path) else {
        return false;
    };
    inferno::flamegraph::from_lines(&mut options, folded.lines(), std::io::BufWriter::new(file))
        .is_ok()
}

fn paint(text: impl std::fmt::Display, color: Rgb) -> String {
    text.to_string().color(color).to_string()
}

fn dim(text: impl std::fmt::Display) -> String {
    text.to_string().color(SUBTEXT0).italic().to_string()
}

fn surface(text: impl std::fmt::Display) -> String {
    paint(text, SURFACE2).to_string()
}

/// Hotter the more of the program it is.
fn heat(share: f64) -> Rgb {
    match share {
        s if s >= 0.25 => RED,
        s if s >= 0.10 => PEACH,
        s if s >= 0.02 => YELLOW,
        _ => SUBTEXT0,
    }
}

fn percent(share: f64) -> String {
    paint(format!("{:>6.1}%", share * 100.0), heat(share)).to_string()
}

/// `total` of `width` cells: first the part that's `own`, in its heat's colour, in whole cells
/// so the rest starts on a cell of its own, at least one if it's any; then the rest, faint.
fn bar(total: f64, own: f64, width: usize) -> String {
    const EIGHTHS: [&str; 8] = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    let eighths = |share: f64| (share.clamp(0.0, 1.0) * (width * 8) as f64).round() as usize;
    let all = eighths(total).max(1);
    let solid = match eighths(own) {
        0 => 0,
        own => (own / 8).max(1),
    }
    .min(all / 8);
    let rest = all - solid * 8;
    let rest = "█".repeat(rest / 8) + EIGHTHS[rest % 8];
    let drawn = solid + rest.chars().count();
    format!(
        "{}{}{}",
        paint("█".repeat(solid), heat(own)),
        surface(rest),
        " ".repeat(width.saturating_sub(drawn))
    )
}

/// In `color`: its percentage's, so the ones that matter stand out.
fn func(name: &str, width: usize, color: Rgb) -> String {
    let name = shorten(&unqualified(name), width);
    let pad = width.saturating_sub(name.chars().count());
    format!("{}{}", paint(name, color), " ".repeat(pad))
}

fn place(place: &str) -> String {
    dim(place)
}

/// Where `f` is, and whether it's C's: the place of its declaration.
fn place_of(f: &Function) -> String {
    match f.c {
        true => format!("{} {}", place(&f.place), paint("C", SKY)),
        false => place(&f.place),
    }
}

/// Where a shader is, without its name: `main.som:12`.
fn shader_place(name: &str) -> &str {
    name.split(' ').next().unwrap_or(name)
}

/// The line at `at`, `main.som:12`, of the program's, highlighted as code is: the first
/// function written in a file of that name tells which.
fn source_line(checked: &Checked, at: &str) -> Option<String> {
    let (file, line) = at.rsplit_once(':')?;
    let line: usize = line.parse().ok()?;
    let source = (checked.mir.funcs.iter())
        .map(|func| &func.span.source)
        .find(|source| Path::new(source.identifier()).file_name().is_some_and(|name| name == file))?;
    let text = source.content().lines().nth(line.checked_sub(1)?)?.trim();
    Some(match ui::color() {
        true => som_driver::highlight(text),
        false => text.to_string(),
    })
}

/// `path`, which in a terminal is a link to it, to click on.
fn file(what: &str, path: &Path, how: &str) -> String {
    let shown = msg![message::path(path.display())].render(ui::color());
    let shown = match (ui::color(), std::path::absolute(path)) {
        (true, Ok(absolute)) => {
            let url = format!("file://{}", absolute.display()).replace(' ', "%20");
            format!("\x1b]8;;{url}\x1b\\{shown}\x1b]8;;\x1b\\")
        }
        _ => shown,
    };
    format!("{what}: {shown} {}", dim(format!("({how})")))
}

fn name_width(lengths: impl Iterator<Item = usize>) -> usize {
    lengths.max().unwrap_or(0).min(LONGEST_NAME)
}

/// `name` without the modules it's in: `som::mem::Alloc::grow` is `Alloc::grow`, and
/// `som::io::read_line` is `io::read_line`, a path keeping its last two names. What it's
/// generic over keeps just its last: `drop<som::data::List<u8>>` is `drop<List<u8>>`.
fn unqualified(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    let mut rest = name;
    while !rest.is_empty() {
        let end = (rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':')))
            .unwrap_or(rest.len());
        let (path, after) = rest.split_at(end);
        let segments: Vec<&str> = path.split("::").collect();
        let kept = if depth == 0 { 2 } else { 1 };
        out.push_str(&segments[segments.len().saturating_sub(kept)..].join("::"));
        let Some(c) = after.chars().next() else { break };
        depth += match c {
            '<' => 1,
            '>' => -1,
            _ => 0,
        };
        out.push(c);
        rest = &after[c.len_utf8()..];
    }
    out
}

/// `name` in `width`: what it's generic over goes first, `Map::insert<…>`, then its end.
fn shorten(name: &str, width: usize) -> String {
    let fits = |name: &str| name.chars().count() <= width;
    if fits(name) {
        return name.to_string();
    }
    if let (Some(open), true) = (name.find('<'), name.ends_with('>')) {
        let general = format!("{}<…>", &name[..open]);
        if fits(&general) {
            return general;
        }
    }
    name.chars()
        .take(width.saturating_sub(1))
        .collect::<String>()
        + "…"
}

/// A time too short for [`ms`]: what a thread of a pass took.
fn nanoseconds(nanoseconds: f64) -> String {
    match nanoseconds {
        ns if ns >= 1e3 => format!("{:.1} µs", ns / 1e3),
        ns if ns >= 10.0 => format!("{ns:.0} ns"),
        ns => format!("{ns:.1} ns"),
    }
}

fn ms(nanoseconds: u64) -> String {
    let ms = nanoseconds as f64 / 1e6;
    match ms {
        ms if ms >= 100.0 => format!("{ms:.0} ms"),
        ms if ms >= 1.0 => format!("{ms:.1} ms"),
        ms if ms >= 0.01 => format!("{:.0} µs", ms * 1e3),
        _ => format!("{:.1} µs", ms * 1e3),
    }
}

fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        assert_eq!(thousands(1234567), "1,234,567");
        assert_eq!(thousands(12), "12");
        assert_eq!(ms(812_400_000), "812 ms");
        assert_eq!(ms(12_340_000), "12.3 ms");
        assert_eq!(ms(56_000), "56 µs");
        assert_eq!(ms(400), "0.4 µs");
    }

    #[test]
    fn names_lose_their_modules() {
        assert_eq!(unqualified("som::mem::Alloc::with_capacity<u8>"), "Alloc::with_capacity<u8>");
        assert_eq!(unqualified("som::io::read_line"), "io::read_line");
        assert_eq!(
            unqualified("drop<som::data::List<som::data::Pair<som::data::string, u32>>>"),
            "drop<List<Pair<string, u32>>>"
        );
        assert_eq!(unqualified("main"), "main");
    }

    #[test]
    fn long_names_lose_their_generics_first() {
        assert_eq!(shorten("Map::insert<string, u32>", 16), "Map::insert<…>");
        assert_eq!(shorten("a_very_long_function_name", 10), "a_very_lo…");
        assert_eq!(shorten("short", 10), "short");
    }

    #[test]
    fn bars_are_as_wide_as_they_say() {
        for (total, own) in [(1.0, 0.3), (0.5, 0.5), (0.0, 0.0), (0.33, 0.01)] {
            let drawn = strip_ansi(&bar(total, own, BAR_WIDTH));
            assert_eq!(drawn.chars().count(), BAR_WIDTH, "{total} {own}: {drawn:?}");
        }
    }
}
