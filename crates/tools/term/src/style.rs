//! Text in the theme's colours.

use owo_colors::OwoColorize;
use som_base::diagnostics::{Rgb, SUBTEXT0, SURFACE2, TEAL};

pub fn paint(text: impl std::fmt::Display, color: Rgb) -> String {
    text.to_string().truecolor(color.0, color.1, color.2).to_string()
}

pub fn bold(text: impl std::fmt::Display, color: Rgb) -> String {
    text.to_string().truecolor(color.0, color.1, color.2).bold().to_string()
}

pub fn teal(text: impl std::fmt::Display) -> String {
    paint(text, TEAL)
}

/// Dim like [`dim`], but upright.
pub fn margin(text: impl std::fmt::Display) -> String {
    paint(text, SUBTEXT0)
}

/// What's said about something, rather than the thing: faint, and slanted.
pub fn dim(text: impl std::fmt::Display) -> String {
    text.to_string().truecolor(SUBTEXT0.0, SUBTEXT0.1, SUBTEXT0.2).italic().to_string()
}

/// Lines and edges: fainter still.
pub fn surface(text: impl std::fmt::Display) -> String {
    paint(text, SURFACE2)
}

pub(crate) const ITALIC: &str = "\x1b[3m";

// Each reset inside `text`, after a coloured name, turns `style` back on.
pub(crate) fn styled(text: &str, style: &str, color: bool) -> String {
    match color {
        true => format!(
            "{style}{}\x1b[0m",
            text.replace("\x1b[0m", &format!("\x1b[0m{style}"))
        ),
        false => text.to_string(),
    }
}
