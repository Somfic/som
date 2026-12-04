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
    fn stripping_takes_out_colours() {
        assert_eq!(strip_ansi("\x1b[1;31merror\x1b[0m: x"), "error: x");
    }
}
