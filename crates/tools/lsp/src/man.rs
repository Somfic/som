//! The C library's documentation: this system's man pages, `man 2 bind`, as Markdown.

use std::collections::HashMap;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

/// The parts of a page that are shown, by their headings.
const SHOWN: &[&str] = &["DESCRIPTION", "RETURN VALUE", "RETURN VALUES", "ERRORS"];

/// How much of each part is shown, in bytes, up to the end of a paragraph: `printf`'s description
/// is a page of its own.
const PART_SHOWN: usize = 1500;

/// The man page of C function `name`, if this system has one and `mandoc` to read it with. It
/// starts both, a tenth of a second, the first time it's asked for `name`.
pub(crate) fn page(name: &str) -> Option<String> {
    static PAGES: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let pages = PAGES.get_or_init(Mutex::default);
    if let Some(page) = pages.lock().ok()?.get(name) {
        return page.clone();
    }
    let page = read(name);
    pages.lock().ok()?.insert(name.to_string(), page.clone());
    page
}

fn read(name: &str) -> Option<String> {
    // Section 2 has the system's calls, 3 the library's functions.
    let found = output(Command::new("man").args(["-w", "-S", "2:3", name]))?;
    let file = Path::new(found.lines().next()?.trim());
    let page = output(Command::new("mandoc").args(["-T", "markdown"]).arg(file))?;
    // `bind.2`, `bind.2.gz`: which section it's in.
    let section =
        (file.file_name()?.to_str()?.split('.')).find(|part| part.starts_with(['2', '3']))?;
    shortened(&page, &format!("man {section} {name}"))
}

/// What `command` prints, if it can be run and succeeds. It's given nothing to read: the editor's
/// messages come in where it would read from.
fn output(command: &mut Command) -> Option<String> {
    let output = command.stdin(Stdio::null()).output().ok()?;
    (output.status.success()).then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

/// What's shown of `page`, `mandoc`'s Markdown: what the function is for, then the parts of
/// [`SHOWN`], and that `command` shows it all.
fn shortened(page: &str, command: &str) -> Option<String> {
    let mut parts: Vec<(&str, String)> = Vec::new();
    for line in page.lines() {
        match line.strip_prefix("# ") {
            Some(heading) => parts.push((heading.trim(), String::new())),
            None => {
                if let Some((_, text)) = parts.last_mut() {
                    text.push_str(line);
                    text.push('\n');
                }
            }
        }
    }
    let part = |wanted: &str| (parts.iter()).find(|(heading, _)| *heading == wanted);
    // `**bind** - bind a name to a socket`
    let (_, names) = part("NAME")?;
    let purpose = names
        .split_once(" - ")
        .map_or(names.as_str(), |(_, purpose)| purpose);
    let mut shown = purpose.split_whitespace().collect::<Vec<_>>().join(" ");
    for (heading, text) in SHOWN.iter().filter_map(|heading| part(heading)) {
        let text = text.trim_matches('\n');
        if text.is_empty() {
            continue;
        }
        let first = &heading[..1];
        let rest = heading[1..].to_lowercase();
        shown.push_str(&format!("\n\n**{first}{rest}**\n\n{}", cut(text)));
    }
    let system = match std::env::consts::OS {
        "macos" => "macOS",
        "linux" => "Linux",
        other => other,
    };
    shown.push_str(&format!(
        "\n\n*From {system}'s `{command}`: other systems can differ.*"
    ));
    Some(shown)
}

/// `text` up to the end of the last paragraph that starts within [`PART_SHOWN`].
fn cut(text: &str) -> String {
    let mut end = 0;
    for paragraph in text.split_inclusive("\n\n") {
        if end + paragraph.len() > PART_SHOWN && end > 0 {
            return format!("{}\n\n…", text[..end].trim_end());
        }
        end += paragraph.len();
    }
    text.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "BIND(2) - System Calls Manual\n\n# NAME\n\n**bind** - bind a name\nto a socket\n\n\
                        # SYNOPSIS\n\n*int*  \n**bind**(*int socket*);\n\n# DESCRIPTION\n\n**bind**()\nassigns a name.\n\n\
                        # RETURN VALUES\n\nZero, or -1.\n\n# HISTORY\n\nOld.\n";

    #[test]
    fn a_page_is_its_purpose_and_the_parts_that_say_how_to_call_it() {
        let shown = shortened(PAGE, "man 2 bind").unwrap();
        assert!(
            shown.starts_with(
                "bind a name to a socket\n\n**Description**\n\n**bind**()\nassigns a name.\n\n\
                 **Return values**\n\nZero, or -1.\n\n*From "
            ),
            "{shown}"
        );
        assert!(shown.contains("`man 2 bind`"), "{shown}");
        assert!(!shown.contains("Old."), "{shown}");
        assert_eq!(shortened("", "man 2 bind"), None);
    }

    #[test]
    fn a_long_part_is_cut_between_paragraphs() {
        let paragraph = "word ".repeat(150);
        let text = [paragraph.trim(); 4].join("\n\n");
        assert_eq!(
            cut(&text),
            format!("{}\n\n…", [paragraph.trim(); 1].join("\n\n"))
        );
        assert_eq!(cut("short"), "short");
    }

    #[test]
    fn a_function_with_no_page_has_none() {
        assert_eq!(page("som_has_no_such_function"), None);
    }
}
