//! This system's man pages of the C library, `man 2 bind`, as `mandoc`'s Markdown.

use std::path::Path;
use std::process::{Command, Stdio};

pub struct Page {
    /// `2` for the system's calls, `3` for the library's functions, with any suffix: `3p`.
    pub section: String,
    pub markdown: String,
}

/// The man page of C function `name`, if this system has one and `mandoc` to read it with. It
/// starts both, a tenth of a second.
pub fn page(name: &str) -> Option<Page> {
    let found = output(Command::new("man").args(["-w", "-S", "2:3", name]))?;
    let file = Path::new(found.lines().next()?.trim());
    let markdown = output(Command::new("mandoc").args(["-T", "markdown"]).arg(file))?;
    // `bind.2`, `bind.2.gz`: which section it's in.
    let section =
        (file.file_name()?.to_str()?.split('.')).find(|part| part.starts_with(['2', '3']))?;
    Some(Page {
        section: section.to_string(),
        markdown,
    })
}

/// What `command` prints, if it can be run and succeeds. It's given nothing to read: the editor's
/// messages come in where it would read from.
fn output(command: &mut Command) -> Option<String> {
    let output = command.stdin(Stdio::null()).output().ok()?;
    (output.status.success()).then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
