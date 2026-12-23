//! What a build runs besides som, shown before it does: `som build` asks about what hasn't been accepted, or stops where
//! nobody can answer; `--accept` accepts it, and `--plan` only shows it all (`docs/build-plan.md`).

use std::io::{IsTerminal, Write};
use std::path::Path;

use som_base::diagnostics::{RED, YELLOW};
use som_base::{Diagnostic, message, msg};
use som_driver::{Line, Plan, Planned, State};
use som_term::{style, text};

use crate::{progress, ui};

/// Whether `plan` may be run: it was accepted before, is with `--accept`, or is now, by who's asked. `command` is what
/// was typed, `som build`, and `path` what of.
pub fn accepted(plan: &Plan, accept: bool, command: &str, path: &Path) -> bool {
    let new: Vec<&Planned> = plan.unaccepted().collect();
    if new.is_empty() {
        return true;
    }
    if accept {
        keep(plan, &new);
        return true;
    }
    progress::hide();
    let mut shown = format!("This build runs code of {} you haven't accepted.\n\n", packages(new.len()));
    for package in &new {
        shown.push_str(&package_text(package, false, som_term::color()));
    }
    let before = plan.packages.len() - new.len();
    if before > 0 {
        let are = if before == 1 { "is" } else { "are" };
        shown.push_str(&format!("  {} more {are} as you accepted before.\n\n", packages(before)));
    }
    eprint!("{shown}");
    let yes = can_answer().then(ask);
    progress::show();
    match yes {
        Some(true) => {
            keep(plan, &new);
            true
        }
        Some(false) => {
            ui::error("not accepted, so nothing has been run");
            false
        }
        None => {
            let again = match path == Path::new(".") {
                true => format!("{command} --accept"),
                false => format!("{command} --accept {}", path.display()),
            };
            ui::diagnostic(
                &Diagnostic::error("nothing has been run: it has to be accepted first, and nobody can be asked here")
                    .with_hint(msg![message::command(again), " accepts it, and builds"]),
            );
            false
        }
    }
}

/// Shows everything `plan` runs, what's accepted too.
pub fn show(plan: &Plan) {
    let color = std::io::stdout().is_terminal() && som_term::color();
    if plan.packages.is_empty() {
        println!("This build runs nothing but som.");
        return;
    }
    println!("This build runs code of {}.\n", packages(plan.packages.len()));
    for package in &plan.packages {
        print!("{}", package_text(package, true, color));
    }
}

fn packages(count: usize) -> String {
    match count {
        1 => "1 package".to_string(),
        n => format!("{n} packages"),
    }
}

fn keep(plan: &Plan, new: &[&Planned]) {
    if let Err(e) = plan.accept() {
        ui::diagnostic(&Diagnostic::warning(format!("what you accepted will be asked again: {e}")));
    }
    let names: Vec<&str> = new.iter().map(|p| p.name.as_str()).collect();
    ui::success("accepted", names.join(", "));
}

/// Whether there's someone to ask: a terminal both ways, and not a machine that builds by itself, which can have
/// one. GitHub's, GitLab's and most others' set `CI`.
fn can_answer() -> bool {
    let automatic = std::env::var("CI").is_ok_and(|v| !v.is_empty() && v != "false" && v != "0");
    !automatic && std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

fn ask() -> bool {
    eprint!("Accept this and build? [y/N] ");
    let _ = std::io::stderr().flush();
    let asked = std::time::Instant::now();
    let mut answer = String::new();
    let read = std::io::stdin().read_line(&mut answer);
    progress::waited(asked.elapsed());
    read.is_ok() && matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// A package's part of the plan. `whole` is all of it; or of one that changed only what did, the line before and the
/// line now.
fn package_text(package: &Planned, whole: bool, color: bool) -> String {
    let dim = |text: &str| if color { style::dim(text) } else { text.to_string() };
    let name = if color { style::teal(&package.name) } else { package.name.clone() };
    let used_by = match package.used_by.is_empty() {
        true => "what's being built".to_string(),
        false => format!("used by {}", package.used_by.join(", ")),
    };
    let mut out = format!("  {name}  {}, {used_by}", short(&package.place));
    if whole && matches!(package.state, State::Accepted) {
        out.push_str(&dim(" (accepted)"));
    }
    out.push('\n');
    match &package.state {
        State::Changed(before) if !whole => {
            let now: Vec<String> = package.lines.iter().map(Line::kept).collect();
            for line in before.iter().filter(|line| !now.contains(line)) {
                let (verb, text) = line.split_once(' ').unwrap_or((line, ""));
                out.push_str(&said("-", verb, text, color));
            }
            for line in (package.lines.iter()).filter(|line| !before.contains(&line.kept())) {
                out.push_str(&line_text(line, "+", color));
            }
        }
        _ => (package.lines.iter()).for_each(|line| out.push_str(&line_text(line, " ", color))),
    }
    out.push('\n');
    out
}

/// Where what's said of a verb starts: `  + compiles  `.
const INDENT: usize = 14;

fn line_text(line: &Line, mark: &str, color: bool) -> String {
    let mut out = said(mark, line.verb, &line.text, color);
    for detail in &line.details {
        for part in wrapped(&short(detail)) {
            let part = if color { style::dim(part) } else { part };
            out.push_str(&format!("{:INDENT$}{part}\n", ""));
        }
    }
    for (what, why) in &line.warnings {
        let warning = format!("! {what} {why}");
        for part in wrapped(&warning) {
            let part = if color { style::bold(part, YELLOW) } else { part };
            out.push_str(&format!("{:INDENT$}{part}\n", ""));
        }
    }
    out
}

fn said(mark: &str, verb: &str, text: &str, color: bool) -> String {
    let mut out = String::new();
    for (i, part) in wrapped(&short(text)).into_iter().enumerate() {
        let start = if i == 0 { format!("  {mark} {verb:<8}  ") } else { " ".repeat(INDENT) };
        let line = format!("{start}{part}");
        out.push_str(&match (color, mark) {
            (true, "-") => style::paint(line, RED),
            _ => line,
        });
        out.push('\n');
    }
    out
}

fn wrapped(said: &str) -> Vec<String> {
    text::wrap(said, som_term::terminal_width().map(|width| width.saturating_sub(INDENT).max(40)))
}

/// `text` with each commit in it as short as it's shown.
fn short(text: &str) -> String {
    let hex = |c: char| c.is_ascii_hexdigit();
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(hex) {
        let (before, from) = rest.split_at(start);
        let (word, after) = from.split_at(from.find(|c| !hex(c)).unwrap_or(from.len()));
        out.push_str(before);
        out.push_str(if word.len() == 40 { &word[..8] } else { word });
        rest = after;
    }
    out + rest
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_commit_is_shown_short() {
        let commit = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(super::short(&format!("a at {commit}: b.c")), "a at 01234567: b.c");
        assert_eq!(super::short("feedbeef é"), "feedbeef é");
    }
}
