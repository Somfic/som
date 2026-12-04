//! Text as a terminal shows it: how wide it is without its colours and links, cut to a width,
//! or broken into lines.

/// Without its colours and links.
pub fn strip_ansi(text: &str) -> String {
    visible(text)
}

/// What `line` shows: without its colours and links.
pub fn visible(line: &str) -> String {
    let mut out = String::new();
    escapes(line, &mut |text, escape| {
        if !escape {
            out.push_str(text);
        }
    });
    out
}

/// How many characters `text` shows.
pub fn width(text: &str) -> usize {
    visible(text).chars().count()
}

/// `line` cut to `width` characters, with `…` for what's cut: its colours and links, escape
/// sequences that take no room, all kept, so each still ends where it did.
pub fn clip(line: &str, width: usize) -> String {
    if self::width(line) <= width {
        return line.to_string();
    }
    let mut out = String::new();
    let mut kept = 0;
    escapes(line, &mut |text, escape| {
        if escape {
            out.push_str(text);
            return;
        }
        kept += 1;
        if kept < width {
            out.push_str(text);
        } else if kept == width {
            out.push('…');
        }
    });
    out
}

/// `text` in lines of `width` at most, broken between words, if there's a width.
pub fn wrap(text: &str, width: Option<usize>) -> Vec<String> {
    let Some(width) = width else {
        return vec![text.to_string()];
    };
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("there's a line");
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(word.to_string());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

/// How long `nanoseconds` is, in the unit that suits it: `56 µs`, `12.3 ms`, `10.1 s`, `2m 05s`,
/// `1h 02m`. Never wider than 10.
pub fn time(nanoseconds: u64) -> String {
    let ms = nanoseconds as f64 / 1e6;
    let seconds = nanoseconds / 1_000_000_000;
    match ms {
        _ if seconds >= 3600 => format!("{}h {:02}m", seconds / 3600, seconds % 3600 / 60),
        _ if seconds >= 60 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        ms if ms >= 1000.0 => format!("{:.1} s", ms / 1e3),
        ms if ms >= 100.0 => format!("{ms:.0} ms"),
        ms if ms >= 1.0 => format!("{ms:.1} ms"),
        ms if ms >= 0.01 => format!("{:.0} µs", ms * 1e3),
        _ => format!("{:.1} µs", ms * 1e3),
    }
}

/// Each character of `line`, and each escape sequence whole, with whether it's one: a colour,
/// `ESC [ … m`, or a link, `ESC ] … ESC \\`.
fn escapes(line: &str, each: &mut dyn FnMut(&str, bool)) {
    let mut chars = line.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if c != '\x1b' {
            each(&line[start..start + c.len_utf8()], false);
            continue;
        }
        let link = chars.next_if(|&(_, c)| c == ']').is_some();
        let mut end = line.len();
        while let Some((at, c)) = chars.next() {
            let ended = match link {
                true => c == '\x1b',
                false => c.is_ascii_alphabetic(),
            };
            if ended {
                end = match link {
                    true => chars.next().map_or(line.len(), |(at, c)| at + c.len_utf8()),
                    false => at + 1,
                };
                break;
            }
        }
        each(&line[start..end], true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipping_keeps_colours_and_links() {
        let line = "\x1b]8;;file:///a\x1b\\link\x1b]8;;\x1b\\ \x1b[31mred\x1b[0m";
        let clipped = clip(line, 4);
        assert_eq!(visible(&clipped), "lin…");
        assert!(clipped.contains("\x1b[31m") && clipped.contains("\x1b]8;;\x1b\\"));
        assert_eq!(clip("short", 10), "short");
    }

    #[test]
    fn sentences_wrap_between_words() {
        assert_eq!(wrap("a bb ccc dddd", Some(6)), ["a bb", "ccc", "dddd"]);
        assert_eq!(wrap("a bb", None), ["a bb"]);
    }

    #[test]
    fn times_in_the_unit_that_suits_them() {
        assert_eq!(time(7_384_000_000_000), "2h 03m");
        assert_eq!(time(125_000_000_000), "2m 05s");
        assert_eq!(time(10_121_000_000), "10.1 s");
        assert_eq!(time(1_000_000_000), "1.0 s");
        assert_eq!(time(812_400_000), "812 ms");
        assert_eq!(time(12_340_000), "12.3 ms");
        assert_eq!(time(56_000), "56 µs");
        assert_eq!(time(400), "0.4 µs");
    }

    #[test]
    fn stripping_takes_out_colours() {
        assert_eq!(strip_ansi("\x1b[1;31merror\x1b[0m: x"), "error: x");
    }
}
