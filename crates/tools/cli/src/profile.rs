//! `som run --profile`: what the program measured, shown as diagnostics are, in their colours.
//! The functions that took longest by their own time, the call tree with each call's share of
//! the program, and the GPU's passes; with a flame graph of it beside the trace.

use owo_colors::OwoColorize;
use som_base::diagnostics::{BLUE, GREEN, PEACH, RED, Rgb, SUBTEXT0, TEAL, TEXT, YELLOW};
use som_base::{message, msg};
use som_driver::Checked;
use som_driver::profile::{Function, Pass, Profile, Tally, UniformIf};
use std::fmt::Write;
use std::path::Path;

use som_term::style::{dim, paint, surface};
use som_term::text::{strip_ansi, time, wrap};
use som_term::{Align, Cell, Column, RenderOptions, Table};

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
const LONGEST_NAME: usize = 40;
/// Narrower than this, a bar isn't drawn; and a name isn't made narrower than this to fit.
const NARROWEST_BAR: usize = 6;
const NARROWEST_NAME: usize = 16;
const FLAME_GRAPH_FILE: &str = "profile.svg";
/// Busy this much of the time, the GPU is what the program waits on.
const BUSY_GPU: f64 = 0.8;
/// A shader that takes this share of the GPU's time, and this long of each frame, in nanoseconds, is worth versions of its
/// own; and how many places for one are said.
const SLOW_SHADER: f64 = 0.05;
const SLOW_IN_FRAME: u64 = 500_000;
const MOST_HINTS: usize = 5;
/// Code that ran for more than this share is needed too often for a version without it to gain much.
const MOSTLY_NEEDED: f64 = 0.9;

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
    let width = som_term::terminal_width();
    let text = render(&profile, graph.as_deref(), &|at| source_line(checked, at), width);
    let text = match width {
        Some(width) => text.lines().map(|line| som_term::text::clip(line, width) + "\n").collect(),
        None => text,
    };
    eprint!("{}", if ui::color() { text } else { strip_ansi(&text) });
}

/// `line` gives the line of the program at `main.som:12`, to show beside what's there.
/// It fits in `width`, if there's one, but for what's cut.
fn render(
    profile: &Profile,
    graph: Option<&Path>,
    line: &dyn Fn(&str) -> Option<String>,
    width: Option<usize>,
) -> String {
    let work = profile.work().max(1) as f64;
    let calls: u64 = profile.functions.iter().map(|f| f.calls).sum();
    let called = profile.functions.iter().filter(|f| f.calls > 0).count();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "\n{}: {} over the whole run{}, {} calls of {} functions {}",
        "profiled".truecolor(GREEN.0, GREEN.1, GREEN.2).bold(),
        time(profile.work()).color(TEXT).bold(),
        match profile.frame_time() {
            Some(frame) => format!(", {} frames of {}", thousands(profile.frames), time(frame).color(TEXT).bold()),
            None => String::new(),
        },
        thousands(calls),
        called,
        dim(format!(
            "(timing them took about {} more)",
            time(profile.whole.saturating_sub(profile.work()))
        )),
    );
    let mut tables = vec![functions(profile, work)];
    tables.extend(call_tree(profile, work));
    let frames = profile.frame_time().map(|_| profile.frames);
    let mut passes: Vec<_> = profile.passes.iter().collect();
    passes.sort_by_key(|p| std::cmp::Reverse(took(p)));
    tables.extend(passes.iter().map(|p| shader(p, work, frames, line)));
    tables.extend(copies(profile, false, frames));
    tables.extend(copies(profile, true, frames));
    out += &som_term::table::render(&tables, width);

    // Whether the GPU is what the program waits on, or what waits.
    if !profile.passes.is_empty() {
        let busy: u64 = profile.passes.iter().map(took).sum();
        // And of each frame, if it showed them.
        let of_frame = match (frames, profile.frame_time()) {
            (Some(frames), Some(frame)) => format!(", {} of each {} frame", time(busy / frames), time(frame)),
            _ => String::new(),
        };
        let busy = busy as f64 / work;
        let shown = match busy * 100.0 {
            busy if busy < 1.0 => format!("{busy:.1}%"),
            busy => format!("{busy:.0}%"),
        };
        let verdict = match busy >= BUSY_GPU {
            true => format!(
                "the GPU was busy {shown} of the time{of_frame}: its passes are what the program waits on"
            ),
            false => format!(
                "the GPU was busy {shown} of the time{of_frame}: the program waits on the CPU, or on the screen \
                 showing a frame, more than on the GPU"
            ),
        };
        out.push('\n');
        for line in wrap(&verdict, width.map(|w| w.saturating_sub(GUTTER.len() + 2))) {
            let _ = writeln!(out, "{GUTTER}{} {}", paint("┆", TEAL), dim(line));
        }
    }

    let hints = variants(profile, frames, line);
    if !hints.is_empty() {
        out.push('\n');
        out += &hints;
    }

    out.push('\n');
    if let Some(graph) = graph {
        let _ = writeln!(
            out,
            "{GUTTER}{} {}",
            surface("┆"),
            file("flame graph", graph)
        );
    }
    if let Some(trace) = &profile.trace {
        let _ = writeln!(
            out,
            "{GUTTER}{} {}",
            surface("┆"),
            file("trace", trace)
        );
    }
    out
}

/// Where an `@variant` would leave code out of a shader that takes long: its `if`s by a uniform that didn't always need the
/// way with much in it.
fn variants(profile: &Profile, frames: Option<u64>, line: &dyn Fn(&str) -> Option<String>) -> String {
    let busy = profile.passes.iter().map(took).sum::<u64>().max(1) as f64;
    let mut passes: Vec<_> = (profile.passes.iter())
        .filter(|p| took(p) as f64 / busy >= SLOW_SHADER)
        .filter(|p| frames.is_none_or(|frames| took(p) / frames.max(1) >= SLOW_IN_FRAME))
        .collect();
    passes.sort_by_key(|p| std::cmp::Reverse(took(p)));
    let mut said: Vec<&UniformIf> = Vec::new();
    for one in passes.iter().flat_map(|p| &p.uniform_ifs) {
        if share_ran(one) <= MOSTLY_NEEDED && said.len() < MOST_HINTS && said.iter().all(|other| other.place != one.place) {
            said.push(one);
        }
    }
    let mut out = String::new();
    for one in said {
        let _ = writeln!(
            out,
            "{GUTTER}{} {} {}  {}",
            paint("▪", TEAL),
            "try `@variant` on the `if` at".color(TEXT),
            place(&one.place),
            line(&one.place).unwrap_or_default(),
        );
        let _ = writeln!(
            out,
            "{GUTTER}  {}",
            dim(format!(
                "`{}` is a uniform, and what's behind it in `{}`, {}, {}: a version without it may be faster",
                one.uniform,
                one.function,
                inside(one),
                ran(one),
            ))
        );
    }
    out
}

/// What's in the way of `one` with much in it: `38 texture lookups and a loop`.
fn inside(one: &UniformIf) -> String {
    let some = |n: u64, what: &str| match n {
        0 => None,
        1 => Some(format!("a {what}")),
        n => Some(format!("{n} {what}s")),
    };
    match (some(one.lookups, "texture lookup"), some(one.loops, "loop")) {
        (Some(lookups), Some(loops)) => format!("{lookups} and {loops}"),
        (Some(one), None) | (None, Some(one)) => one,
        (None, None) => format!("{} lines of WGSL", one.lines),
    }
}

/// The share of the times `one` was reached that it went the way with much in it: all, if it never was.
fn share_ran(one: &UniformIf) -> f64 {
    match one.much + one.little {
        0 => 1.0,
        all => one.much as f64 / all as f64,
    }
}

/// How often `one` went the way with much in it.
fn ran(one: &UniformIf) -> String {
    match share_ran(one) {
        0.0 => "never ran".to_string(),
        share if share < 0.01 => "ran under 1% of the time".to_string(),
        share => format!("ran {:.0}% of the time", share * 100.0),
    }
}

/// What was copied to the GPU, or back from it if `back`, as the call tree is drawn: each call
/// that copied, under the calls that led to it, by the bytes it and those it made copied, and
/// what it copied itself. Of a frame, if it showed `frames` of them, as what's sent each frame
/// is the cost.
fn copies(profile: &Profile, back: bool, frames: Option<u64>) -> Option<Table> {
    let copied: Vec<_> = profile.transfers.iter().filter(|t| t.back == back).collect();
    let all: u64 = copied.iter().map(|t| t.bytes).sum();
    if copied.is_empty() || all == 0 {
        return None;
    }
    // A frame's, only if there's a copy or more each frame: what's copied once is in all.
    let copies: u64 = copied.iter().map(|t| t.times).sum();
    let frames = frames.filter(|&f| copies >= f);
    let each = frames.unwrap_or(1).max(1);
    // By call: what it and those under it copied, and what it copied itself, by kind.
    let n = profile.nodes.len();
    let mut under = vec![(0u64, 0u64); n];
    let mut own: Vec<Vec<&str>> = vec![Vec::new(); n];
    let mut own_bytes = vec![0u64; n];
    let mut outside = (0u64, 0u64);
    for t in &copied {
        let Some(node) = t.node else {
            outside.0 += t.bytes;
            outside.1 += t.times;
            continue;
        };
        own_bytes[node] += t.bytes;
        if !own[node].contains(&t.what.as_str()) {
            own[node].push(&t.what);
        }
        let mut at = Some(node);
        while let Some(i) = at {
            under[i].0 += t.bytes;
            under[i].1 += t.times;
            at = profile.nodes[i].parent;
        }
    }
    let share = |bytes: u64| bytes as f64 / all as f64;
    let shown = |&node: &usize| under[node].0 > 0 && share(under[node].0) >= SMALLEST_CALL;
    let children = profile.children();
    let stacked = |mut calls: Vec<usize>, prefix: &str| {
        calls.sort_by_key(|&node| under[node].0);
        (calls.iter().enumerate())
            .map(|(i, &node)| (node, prefix.to_string(), i == 0))
            .collect::<Vec<_>>()
    };
    let row = |bytes: u64, times: u64, own: u64, name: Cell, what: String, place: String| {
        let (total, mine) = (share(bytes), share(own));
        vec![
            Cell::text(size(bytes / each)),
            Cell::text(percent_in(total, heat(mine))),
            bar_cell(total, mine),
            Cell::text(per_frame(times, each)),
            name,
            Cell::text(dim(what)),
            Cell::text(place),
        ]
    };
    let mut rows = Vec::new();
    let mut hidden = 0;
    let (roots, small): (Vec<usize>, Vec<usize>) = profile.roots().into_iter().partition(shown);
    hidden += small.iter().filter(|&&r| under[r].0 > 0).count();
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
        let f = &profile.functions[profile.nodes[node].function];
        let (bytes, times) = under[node];
        let name = name_cell(&format!("{prefix}{branch}"), &f.name, heat(share(own_bytes[node])));
        rows.push(row(bytes, times, own_bytes[node], name, own[node].join(", "), place_of(f)));
        let below = match (parent, depth >= DEEPEST) {
            (None, _) | (_, true) => prefix.clone(),
            (Some(_), false) => format!("{prefix}{}", if last { "   " } else { "│  " }),
        };
        let (next, small): (Vec<usize>, Vec<usize>) = children[node].iter().copied().partition(shown);
        hidden += small.iter().filter(|&&c| under[c].0 > 0).count();
        stack.extend(stacked(next, &below));
    }
    if outside.0 > 0 {
        let name = Cell::text(dim("outside any call"));
        rows.push(row(outside.0, outside.1, outside.0, name, String::new(), String::new()));
    }
    if hidden > 0 {
        rows.push(more(format!("and {hidden} more calls, each under {}% of it", SMALLEST_CALL * 100.0)));
    }
    let of = if frames.is_some() { "a frame" } else { "in all" };
    Some(Table {
        title: heading(if back { "read back from the GPU" } else { "sent to the GPU" }),
        columns: vec![
            first(of),
            share_column(),
            bar_column(),
            Column::new("copies", "copies", Align::Right).min(8),
            names("name", "call tree"),
            Column::new("what", "", Align::Left),
            Column::new("place", "", Align::Left),
        ],
        rows,
    })
}

/// `bytes` as a size to read: `12.3 MB`.
fn size(bytes: u64) -> String {
    let b = bytes as f64;
    match b {
        b if b >= 1e9 => format!("{:.2} GB", b / 1e9),
        b if b >= 1e6 => format!("{:.2} MB", b / 1e6),
        b if b >= 1e3 => format!("{:.1} kB", b / 1e3),
        b => format!("{b:.0} B"),
    }
}

/// `count` copies over `each` frames: whole where it's whole, and under one a frame as a share.
fn per_frame(count: u64, each: u64) -> String {
    let per = count as f64 / each as f64;
    match per {
        per if per.fract() == 0.0 => format!("{per:.0}"),
        per if per < 0.1 => format!("{per:.3}"),
        per => format!("{per:.1}"),
    }
}

/// The column every table starts with: its time, or how many times.
fn first(header: &str) -> Column {
    Column::new("first", header, Align::Right).min(10)
}

fn share_column() -> Column {
    Column::new("share", "", Align::Right).min(7).gap(1)
}

fn bar_column() -> Column {
    Column::new("bar", "", Align::Left).grows(NARROWEST_BAR, BAR_WIDTH, 1)
}

/// The names of functions: of the CPU's, `key` "name", or of what a shader counted.
fn names(key: &'static str, header: &str) -> Column {
    Column::new(key, header, Align::Left).grows(NARROWEST_NAME, LONGEST_NAME, 2)
}

/// A bar of `total` with `own` of it drawn hot, as wide as its column.
fn bar_cell(total: f64, own: f64) -> Cell {
    Cell::fit(usize::MAX, move |width| som_term::bar(total, own, width, heat(own)))
}

/// `name` after `prefix`, the branches of a tree, in `color`: shortened to fit its column.
fn name_cell(prefix: &str, name: &str, color: Rgb) -> Cell {
    let (prefix, name) = (prefix.to_string(), unqualified(name));
    let natural = prefix.chars().count() + name.chars().count();
    Cell::fit(natural, move |width| {
        let left = width.saturating_sub(prefix.chars().count());
        format!("{}{}", surface(&prefix), func(&name, left, color))
    })
}

/// The `… and 12 more` after a table's last row.
fn more(said: String) -> Vec<Cell> {
    vec![Cell::text(dim("…")), Cell::Rest(dim(said))]
}

/// The functions, by their own time.
fn functions(profile: &Profile, work: f64) -> Table {
    let mut functions: Vec<_> = profile.functions.iter().filter(|f| f.calls > 0).collect();
    functions.sort_by_key(|f| std::cmp::Reverse(f.own));
    let mut rows: Vec<Vec<Cell>> = (functions.iter().take(MOST_FUNCTIONS))
        .map(|f| {
            let share = f.own as f64 / work;
            vec![
                Cell::text(time(f.own)),
                Cell::text(percent(share)),
                bar_cell(share, share),
                Cell::text(count(f.calls)),
                name_cell("", &f.name, heat(share)),
                Cell::text(place_of(f)),
            ]
        })
        .collect();
    if functions.len() > MOST_FUNCTIONS {
        rows.push(more(format!("and {} more", functions.len() - MOST_FUNCTIONS)));
    }
    Table {
        title: heading("functions"),
        columns: vec![
            first("own"),
            share_column(),
            bar_column(),
            Column::new("calls", "calls", Align::Right).min(11),
            names("name", "function"),
            Column::new("place", "", Align::Left),
        ],
        rows,
    }
}

/// The call tree, each call by its total time: the flame graph, on its side.
fn call_tree(profile: &Profile, work: f64) -> Option<Table> {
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
        let n = &profile.nodes[node];
        let f = &profile.functions[n.function];
        let (total, own) = share(node);
        rows.push(vec![
            Cell::text(time(n.total)),
            Cell::text(percent_in(total, heat(own))),
            bar_cell(total, own),
            Cell::text(count(n.calls)),
            name_cell(&format!("{prefix}{branch}"), &f.name, heat(own)),
            Cell::text(place_of(f)),
        ]);
        let below = match (parent, depth >= DEEPEST) {
            (None, _) | (_, true) => prefix.clone(),
            (Some(_), false) => format!("{prefix}{}", if last { "   " } else { "│  " }),
        };
        let (next, small): (Vec<usize>, Vec<usize>) =
            children[node].iter().copied().partition(shown);
        hidden += small.len();
        stack.extend(stacked(next, &below));
    }
    if rows.is_empty() {
        return None;
    }
    if hidden > 0 {
        rows.push(more(format!(
            "and {hidden} more calls, each under {}% of the time",
            SMALLEST_CALL * 100.0
        )));
    }
    Some(Table {
        title: heading("calls"),
        columns: vec![
            first("total"),
            share_column(),
            bar_column(),
            Column::new("calls", "calls", Align::Right).min(11),
            names("name", "call tree"),
            Column::new("place", "", Align::Left),
        ],
        rows,
    })
}

/// A GPU pass's shader, under its name, `fragment`, or a closure, which has none, under its line.
/// Run as many times in every frame, it's by the frame alone, as the CPU's functions are by their
/// own time: a total is only that times how many frames there were, and how many times it ran in
/// each only said if it's more than once. Any other is in all, and by the pass.
fn shader(p: &Pass, work: f64, frames: Option<u64>, line: &dyn Fn(&str) -> Option<String>) -> Table {
    let at = shader_place(&p.name);
    // And what kind of shader it is: `crt  fragment shader  screen.som:175`.
    let kind = dim(match p.stage.as_str() {
        "shader" => "shader".to_string(),
        stage => format!("{stage} shader"),
    });
    let title = match shader_name(&p.name) {
        Some(name) => format!("{}  {kind}  {}", heading(&unqualified(name)), place(at)),
        None => format!("{}  {kind}  {}", heading(at), line(at).unwrap_or_default()),
    };
    // Each shader by what its threads are.
    let per_thread = match p.each.as_str() {
        "pixel" => "per pixel",
        "element" => "per element",
        _ => "per thread",
    };
    let ran = p.ran.max(p.passes);
    let every = frames.and_then(|frames| every_frame(ran, frames).map(|each| (frames, each)));
    let by_pass = every.is_none();
    let ran_column = match every {
        Some((_, 1)) => None,
        Some(_) => Some("per frame"),
        None => Some("passes"),
    };
    let mut columns = vec![first(if by_pass { "total" } else { "per frame" }), share_column(), bar_column()];
    if by_pass {
        columns.push(Column::new("per pass", "per pass", Align::Right).min(10));
    }
    columns.push(Column::new("per thread", per_thread, Align::Right).min(11));
    if let Some(header) = ran_column {
        columns.push(Column::new("ran", header, Align::Right).min(11));
    }
    columns.push(names("counted", "").gap(2 + INDENT.len()));
    columns.push(Column::new("counted place", "", Align::Left));
    // The line it's on, in what's left: cut if there's not enough.
    columns.push(Column::new("line", "", Align::Left).grows(0, usize::MAX, 0));

    let share = took(p) as f64 / work;
    let (first, ran) = match every {
        Some((frames, each)) => (took(p) / frames.max(1), format!("{each}×")),
        None => (took(p), count(ran)),
    };
    let mut row = vec![Cell::text(time(first)), Cell::text(percent(share)), bar_cell(share, share)];
    if by_pass {
        row.push(Cell::text(time(p.total / p.passes.max(1))));
    }
    row.push(Cell::text(match thread_took(p) {
        None => dim("–"),
        Some(took) => nanoseconds(took),
    }));
    if ran_column.is_some() {
        row.push(Cell::text(ran));
    }
    let mut rows = vec![row];
    rows.extend(tallies(p, line, every.map(|(frames, _)| frames), ran_column.is_some()));
    Table { title, columns, rows }
}

/// What `pass`'s shader counted it ran, under it: each function and loop, most first, by how
/// many times in all, in a pass and in a thread, `33×`. How often isn't how long, but what runs most
/// is where to look. Not the shader itself, nor the functions that ran just as often, once in each
/// thread, which says nothing the shader's own row doesn't. By the frame, if there are `frames`,
/// or in all and by the pass; with an empty cell where the shader says how many times it ran, if
/// it says.
fn tallies(
    pass: &Pass,
    line: &dyn Fn(&str) -> Option<String>,
    frames: Option<u64>,
    ran: bool,
) -> Vec<Vec<Cell>> {
    let entry = entry(pass);
    let once = entry.map_or(threads(pass), |entry| entry.count);
    let mut tallies: Vec<_> = (pass.tallies.iter())
        .filter(|t| !entry.is_some_and(|entry| std::ptr::eq(*t, entry)))
        .filter(|t| t.looped || once == 0 || t.count != once)
        .collect();
    tallies.sort_by_key(|t| std::cmp::Reverse(t.count));
    let most = tallies.first().map_or(1.0, |t| t.count.max(1) as f64);
    (tallies.iter())
        .map(|t| {
            let share = t.count as f64 / most;
            let per = |n: u64| format!("{}×", ratio(t.count as f64 / n.max(1) as f64));
            let named = match t.looped {
                true => format!("loop in {}", t.function),
                false => t.function.clone(),
            };
            let mut row = match frames {
                Some(frames) => vec![Cell::text(per(frames)), Cell::text(""), bar_cell(share, share)],
                None => vec![
                    Cell::text(format!("{}×", count(t.count))),
                    Cell::text(""),
                    bar_cell(share, share),
                    Cell::text(per(pass.ran.max(pass.passes))),
                ],
            };
            row.push(Cell::text(match threads(pass) {
                0 => dim("–"),
                threads => per(threads),
            }));
            if ran {
                row.push(Cell::text(""));
            }
            row.push(name_cell("", &named, heat(share)));
            row.push(Cell::text(place(&t.place)));
            row.push(Cell::text(line(&t.place).unwrap_or_default()));
            row
        })
        .collect()
}

/// How far what a shader counted is in from the shader, under the name.
const INDENT: &str = "  ";

/// The count of `pass`'s shader itself: the function the shader is, run once in each thread.
fn entry(pass: &Pass) -> Option<&Tally> {
    let at = shader_place(&pass.name);
    pass.tallies.iter().find(|t| !t.looped && t.place == at)
}

/// How long all of `pass`'s passes took: those timed, and as long as they took on average for
/// each that wasn't.
fn took(pass: &Pass) -> u64 {
    let ran = pass.ran.max(pass.passes);
    (pass.total as f64 * ran as f64 / pass.passes.max(1) as f64) as u64
}

/// How long a thread of `pass` took, in nanoseconds, if the number of threads is known.
fn thread_took(pass: &Pass) -> Option<f64> {
    let timed = match pass.threads {
        // Those of the passes timed, from all it ran, as its shader counted them.
        0 => threads(pass) as f64 * pass.passes as f64 / pass.ran.max(1) as f64,
        threads => threads as f64,
    };
    (timed > 0.0).then(|| pass.total as f64 / timed)
}

/// How many threads ran all of `pass`'s passes: as the host said, or as its shader counted, if
/// it didn't.
fn threads(pass: &Pass) -> u64 {
    match (pass.all_threads, entry(pass)) {
        (0, Some(entry)) => entry.count,
        (threads, _) => threads,
    }
}

/// How many times something ran for each of something else: `33.5`, or `48` if it's whole.
fn ratio(ratio: f64) -> String {
    match ratio {
        r if r >= 1000.0 || (r - r.round()).abs() < 0.005 => count(r.round() as u64),
        r if r >= 100.0 => format!("{r:.0}"),
        r if r >= 10.0 => format!("{r:.1}"),
        r => format!("{r:.2}"),
    }
}

/// How many times a shader that ran `passes` times ran in each of `frames`, if it ran as many
/// in every one: but for a couple at the start or the end, before the first was shown.
fn every_frame(passes: u64, frames: u64) -> Option<u64> {
    let each = (passes as f64 / frames.max(1) as f64).round() as u64;
    (frames > 0 && each > 0 && passes.abs_diff(each * frames) <= 2 * each).then_some(each)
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

/// A table's name, on its top edge.
fn heading(name: &str) -> String {
    som_term::style::bold(name, BLUE)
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
    percent_in(share, heat(share))
}

/// `share`, in `color`: a call's whole share in the heat of its own, as its name is.
fn percent_in(share: f64, color: Rgb) -> String {
    paint(format!("{:>6.1}%", share * 100.0), color).to_string()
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

/// Where `f` is: the place of its declaration.
fn place_of(f: &Function) -> String {
    place(&f.place)
}

/// Where a shader is, without its name: `main.som:12`.
fn shader_place(name: &str) -> &str {
    name.split(' ').next().unwrap_or(name)
}

/// The name of the function a shader is, `fragment` of `main.som:35 fragment`, if it has one.
fn shader_name(name: &str) -> Option<&str> {
    name.split_once(' ').map(|(_, name)| name.trim()).filter(|name| !name.is_empty())
}

/// The line at `at`, `main.som:12`, of the program's or a library's, highlighted as code is: the
/// first file of that name.
fn source_line(checked: &Checked, at: &str) -> Option<String> {
    let (file, line) = at.rsplit_once(':')?;
    let line: usize = line.parse().ok()?;
    let source = (checked.ast.modules.iter())
        .flat_map(|module| &module.files)
        .find(|source| Path::new(source.identifier()).file_name().is_some_and(|name| name == file))?;
    // Without the `{` it opens a block with: `while bit > 0`; and without `pub`, which says
    // nothing about how long it takes: `fn min(self, other: f32) -> f32`.
    let text = source.content().lines().nth(line.checked_sub(1)?)?.trim();
    let text = text.strip_suffix('{').unwrap_or(text).trim_end();
    let text = text.strip_prefix("pub ").unwrap_or(text);
    Some(match ui::color() {
        true => som_driver::highlight(text),
        false => text.to_string(),
    })
}

/// `path`, which in a terminal is a link to it, to click on.
fn file(what: &str, path: &Path) -> String {
    let options = RenderOptions { color: ui::color(), highlight: None };
    let shown = som_term::message(&msg![message::path(path.display())], options);
    let shown = match (ui::color(), std::path::absolute(path)) {
        (true, Ok(absolute)) => {
            let url = format!("file://{}", absolute.display()).replace(' ', "%20");
            format!("\x1b]8;;{url}\x1b\\{shown}\x1b]8;;\x1b\\")
        }
        _ => shown,
    };
    format!("{what}: {shown}")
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

/// `n`, in a column: exactly up to a million, `999,999`; then to three figures, `16.6M`, `6.57B`,
/// so it fits.
fn count(n: u64) -> String {
    if n < 1_000_000 {
        return thousands(n);
    }
    let (n, unit) = match n as f64 {
        n if n >= 1e12 => (n / 1e12, "T"),
        n if n >= 1e9 => (n / 1e9, "B"),
        n => (n / 1e6, "M"),
    };
    match n {
        n if n >= 100.0 => format!("{n:.0}{unit}"),
        n if n >= 10.0 => format!("{n:.1}{unit}"),
        n => format!("{n:.2}{unit}"),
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
        assert_eq!(count(999_999), "999,999");
        assert_eq!(count(16_557_266), "16.6M");
        assert_eq!(count(6_573_234_651), "6.57B");
        assert_eq!(count(316_000_000), "316M");
        assert_eq!(ratio(48.0), "48");
        assert_eq!(ratio(33.5), "33.5");
        assert_eq!(ratio(0.25), "0.25");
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
    fn shader_names() {
        assert_eq!(shader_name("main.som:35 fragment"), Some("fragment"));
        assert_eq!(shader_name("main.som:40"), None);
        assert_eq!(shader_place("main.som:35 fragment"), "main.som:35");
    }

    #[test]
    fn a_variant_is_hinted_at_where_a_slow_shader_seldom_needs_what_a_uniform_picks() {
        let hints = |other: u64, much: u64, little: u64| {
            let text = format!(
                "whole\t1000000000\t0\ngpu\t10\t{other}\t100\t10\t100\tpixel\tfragment\tmain.som:3 shade\n\
                 gpu\t10\t1000000000\t100\t10\t100\tpixel\tfragment\tmain.som:9 other\n\
                 count\t1\tfn shade main.som:3\n\
                 count\t{much}\tmuch u.fog 2 1 30 shade main.som:4\ncount\t{little}\tlittle u.fog 2 1 30 shade main.som:4\n"
            );
            strip_ansi(&variants(&Profile::parse(&text).unwrap(), None, &|_| Some("if u.fog {".into())))
        };
        assert_eq!(
            hints(1, 0, 100),
            "  ▪ try `@variant` on the `if` at main.som:4  if u.fog {\n    `u.fog` is a uniform, and what's behind it in \
             `shade`, 2 texture lookups and a loop, never ran: a version without it may be faster\n"
        );
        assert!(hints(1, 25, 75).contains("ran 25% of the time"));
        // Nearly always needed, or never reached, there's little to leave out.
        assert_eq!(hints(1, 99, 1), "");
        assert_eq!(hints(1, 0, 0), "");
    }

    #[test]
    fn a_shader_that_takes_little_has_no_hints() {
        let text = "whole\t1000000000\t0\ngpu\t10\t10\t100\t10\t100\tpixel\tfragment\tmain.som:3 shade\n\
                    count\t0\tmuch u.fog 2 1 30 shade main.som:4\ncount\t9\tlittle u.fog 2 1 30 shade main.som:4\n\
                    gpu\t10\t1000000\t100\t10\t100\tpixel\tfragment\tmain.som:9 other\n";
        assert_eq!(variants(&Profile::parse(text).unwrap(), None, &|_| None), "");
    }

    #[test]
    fn every_frames() {
        assert_eq!(every_frame(600, 600), Some(1));
        assert_eq!(every_frame(601, 600), Some(1));
        assert_eq!(every_frame(598, 600), Some(1));
        assert_eq!(every_frame(1797, 600), Some(3));
        assert_eq!(every_frame(1, 600), None);
        assert_eq!(every_frame(300, 600), None);
        assert_eq!(every_frame(650, 600), None);
        assert_eq!(every_frame(5, 0), None);
    }
}
