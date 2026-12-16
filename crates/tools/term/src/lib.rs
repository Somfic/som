//! What the tools show in a terminal, in the theme's colours: diagnostics, with the lines they
//! point at; tables, in boxes, whose columns line up; and bars. Without colour, in a file or a
//! pipe, the same without escape codes.

pub mod diagnostic;
pub mod live;
pub mod style;
pub mod table;
pub mod text;

use std::io::IsTerminal;
use std::sync::OnceLock;

use owo_colors::{OwoColorize, Style};
use som_base::diagnostics::*;
use som_base::message::{Kind, Part, Tally};
use som_base::{Diagnostic, Message, Severity};

pub use diagnostic::{Highlighter, RenderOptions, plain};
pub use table::{Align, Cell, Column, Table};

static COLOR: OnceLock<bool> = OnceLock::new();

/// Whether what's shown is in colour: when it goes to a terminal, and `NO_COLOR` isn't set.
pub fn color() -> bool {
    *COLOR.get_or_init(|| {
        std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty())
    })
}

/// Shows `diagnostic`, its code highlighted by `highlight`. Ones with code snippets are followed
/// by a blank line, to keep consecutive ones apart.
pub fn print_diagnostic(diagnostic: &Diagnostic, highlight: Option<Highlighter>) {
    let mut text = diagnostic::render(diagnostic, RenderOptions { color: color(), highlight });
    if !diagnostic.labels.is_empty() {
        text.push('\n');
    }
    eprint!("{text}");
}

/// Shows `tables`, as wide as the terminal.
pub fn print_table(tables: &[Table]) {
    eprint!("{}", table::render(tables, terminal_width()));
}

/// How wide the terminal shown to is, if it is one: `$COLUMNS` otherwise, if set.
pub fn terminal_width() -> Option<usize> {
    match terminal_size_of_stderr() {
        Some(width) => Some(width),
        None => std::env::var("COLUMNS").ok()?.parse().ok(),
    }
}

fn terminal_size_of_stderr() -> Option<usize> {
    let (terminal_size::Width(width), _) = terminal_size::terminal_size_of(std::io::stderr())?;
    Some(width as usize)
}

/// `message`, each part of the program in it in its colour; or between backticks, without.
pub fn message(message: &Message, options: RenderOptions) -> String {
    if !options.color {
        return message.plain();
    }
    let mut out = String::new();
    for part in &message.0 {
        match part {
            Part::Text(s) => out.push_str(s),
            Part::Code(s) => out.push_str(&options.highlight(s)),
            Part::Type(s) => out.push_str(&paint(s, YELLOW, Style::new())),
            Part::Path(s) => out.push_str(&paint(s, LAVENDER, Style::new())),
            Part::Command(s) => out.push_str(&paint(s, SKY, Style::new())),
            Part::Tally(kind, s) => out.push_str(&paint(s, match kind {
                Tally::Errors => RED,
                Tally::Warnings => YELLOW,
                Tally::Hints => BLUE,
            }, Style::new().bold())),
            Part::Name(kind, s) => out.push_str(&match kind {
                Kind::Var => paint(s, TEXT, Style::new().bold()),
                Kind::Func => paint(s, BLUE, Style::new()),
                Kind::Struct => paint(s, PEACH, Style::new()),
                Kind::Field => paint(s, TEAL, Style::new()),
                Kind::Keyword => paint(s, MAUVE, Style::new().italic()),
                Kind::Module => paint(s, GREEN, Style::new()),
            }),
        }
    }
    out
}

fn paint(s: &str, color: Rgb, style: Style) -> String {
    s.style(style.truecolor(color.0, color.1, color.2)).to_string()
}

/// `error`, `warning`, or what happened, `built`, in its colour.
pub fn severity(severity: &Severity) -> String {
    style::bold(severity.name(), severity_color(severity))
}

pub(crate) fn severity_color(severity: &Severity) -> Rgb {
    match severity {
        Severity::Error => RED,
        Severity::Warning => YELLOW,
        Severity::Note | Severity::Hint => BLUE,
        Severity::Success(_) => GREEN,
    }
}

/// `total` of `width` cells, to an eighth of one: first the part that's `own`, in `color`, at
/// least an eighth if it's any; then the rest, faint. The cell where one turns into the other is
/// both: the own part's eighths in its colour, on the rest's. Without colour, the two look the
/// same, so it's all of it, without a cell of both.
pub fn bar(total: f64, own: f64, width: usize, color: Rgb) -> String {
    if width == 0 {
        return String::new();
    }
    const EIGHTHS: [&str; 8] = ["", "▏", "▎", "▍", "▌", "▋", "▊", "▉"];
    let eighths = |share: f64| (share.clamp(0.0, 1.0) * (width * 8) as f64).round() as usize;
    let all = eighths(total).max(1);
    let own = match eighths(own) {
        _ if !self::color() => 0,
        0 if own > 0.0 => 1,
        own => own,
    }
    .min(all);
    let mut drawn = own / 8;
    let mut out = style::paint("█".repeat(drawn), color);
    if own % 8 > 0 {
        let part = EIGHTHS[own % 8].truecolor(color.0, color.1, color.2);
        // On the rest, if that goes on past this cell.
        match all >= (drawn + 1) * 8 {
            true => out += &part.on_truecolor(SURFACE2.0, SURFACE2.1, SURFACE2.2).to_string(),
            false => out += &part.to_string(),
        }
        drawn += 1;
    }
    let rest = all.saturating_sub(drawn * 8);
    out += &style::surface("█".repeat(rest / 8) + EIGHTHS[rest % 8]);
    drawn += rest / 8 + usize::from(rest % 8 > 0);
    out + &" ".repeat(width.saturating_sub(drawn))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_are_as_wide_as_they_say() {
        for (total, own) in [(1.0, 1.0), (0.5, 0.25), (0.33, 0.0), (0.0, 0.0), (0.07, 0.07)] {
            let drawn = text::strip_ansi(&bar(total, own, 20, RED));
            assert_eq!(drawn.chars().count(), 20, "{total} {own}: {drawn:?}");
        }
    }
}
