use std::{
    fmt::Debug,
    ops::Range,
    path::PathBuf,
    sync::{Arc, OnceLock},
};

/// Raw source with the caller's file as its path, so relative paths in it resolve.
#[macro_export]
macro_rules! source_raw {
    ($source:expr) => {
        $crate::Source::from_raw_at($source, concat!(env!("CARGO_MANIFEST_DIR"), "/", file!()))
    };
}

/// A source text, with where it came from.
#[derive(Clone)]
pub struct Source {
    path: Option<PathBuf>,
    content: Arc<str>,
    /// Where each line starts, worked out the first time a position is asked for.
    line_starts: Arc<OnceLock<Vec<usize>>>,
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.content == other.content
    }
}

impl Eq for Source {}

impl Source {
    fn new(path: Option<PathBuf>, content: Arc<str>) -> Self {
        Source {
            path,
            content,
            line_starts: Arc::default(),
        }
    }

    pub fn content(&self) -> &str {
        &self.content
    }

    pub fn identifier(&self) -> &str {
        match &self.path {
            None => "<input>",
            Some(path) => path.to_str().unwrap_or("<unknown>"),
        }
    }

    pub fn from_raw(source: impl Into<Arc<str>>) -> Self {
        Source::new(None, source.into())
    }

    pub fn from_raw_at(source: impl Into<Arc<str>>, context_path: impl Into<PathBuf>) -> Self {
        Source::new(Some(context_path.into()), source.into())
    }

    pub fn from_file(file: impl Into<PathBuf>) -> std::io::Result<Self> {
        let file = file.into();
        let content = std::fs::read_to_string(&file)?;
        Ok(Source::new(Some(file), Arc::from(content)))
    }

    /// The 1-based line and column (in chars) of byte `offset`.
    pub fn position(&self, offset: usize) -> (usize, usize) {
        let starts = self.line_starts.get_or_init(|| {
            let newlines = self.content.match_indices('\n').map(|(i, _)| i + 1);
            std::iter::once(0).chain(newlines).collect()
        });
        let line = starts.partition_point(|&start| start <= offset);
        let start = starts[line - 1];
        let col = 1 + (self.content[start..].char_indices())
            .take_while(|&(i, _)| start + i < offset)
            .count();
        (line, col)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub line: usize,
    pub col: usize,
}

impl Position {
    pub fn new(line: usize, col: usize) -> Self {
        Self { line, col }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Span {
    pub start: Position,
    pub end: Position,
    pub start_offset: usize,
    pub length: usize,
    pub source: Arc<Source>,
}

impl Debug for Span {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Span")
            .field("start", &self.start)
            .field("end", &self.end)
            .field("start_offset", &self.start_offset)
            .field("length", &self.length)
            .finish()
    }
}

impl Span {
    pub fn new(
        start_line: usize,
        start_col: usize,
        end_line: usize,
        end_col: usize,
        start_offset: usize,
        length: usize,
        source: Arc<Source>,
    ) -> Self {
        Self {
            start: Position {
                line: start_line,
                col: start_col,
            },
            end: Position {
                line: end_line,
                col: end_col,
            },
            start_offset,
            length,
            source,
        }
    }

    pub fn from_range(range: Range<usize>, source: Arc<Source>) -> Self {
        let start_offset = range.start;
        let length = range.end - range.start;

        let (start_line, start_col) = source.position(start_offset);
        let (end_line, end_col) = source.position(range.end);

        Self {
            start: Position {
                line: start_line,
                col: start_col,
            },
            end: Position {
                line: end_line,
                col: end_col,
            },
            start_offset,
            length,
            source,
        }
    }

    pub fn get_line(&self) -> Option<Arc<str>> {
        self.source
            .content()
            .lines()
            .nth(self.start.line.saturating_sub(1))
            .map(|s| s.into())
    }

    pub fn get_text(&self) -> Arc<str> {
        let end = (self.start_offset + self.length).min(self.source.content().len());
        (&self.source.content()[self.start_offset..end]).into()
    }

    pub fn empty(source: Arc<Source>) -> Self {
        Span {
            start: Position { line: 1, col: 1 },
            end: Position { line: 1, col: 1 },
            start_offset: 0,
            length: 0,
            source,
        }
    }

    pub fn merge(&self, other: &Span) -> Span {
        let (first, second) = if self.start_offset <= other.start_offset {
            (self, other)
        } else {
            (other, self)
        };

        let end_offset =
            (second.start_offset + second.length).max(first.start_offset + first.length);
        let length = end_offset - first.start_offset;

        Span {
            start: first.start,
            end: second.end,
            start_offset: first.start_offset,
            length,
            source: first.source.clone(),
        }
    }

    pub fn last_char(&self) -> Span {
        let end = self.start_offset + self.length;
        Span::from_range(
            end.saturating_sub(1).max(self.start_offset)..end,
            self.source.clone(),
        )
    }

    pub fn before(&self) -> Span {
        Span {
            start: self.start,
            end: self.start,
            start_offset: self.start_offset,
            length: 0,
            source: self.source.clone(),
        }
    }

    pub fn after(&self) -> Span {
        Span {
            start: self.end,
            end: self.end,
            start_offset: self.start_offset + self.length,
            length: 0,
            source: self.source.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Source;

    /// What `Source::position` must agree with: a scan from the start.
    fn scanned(source: &str, offset: usize) -> (usize, usize) {
        let (mut line, mut col) = (1, 1);
        for (i, ch) in source.char_indices() {
            if i >= offset {
                break;
            }
            if ch == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    }

    #[test]
    fn position_matches_a_scan() {
        for text in ["", "\n", "ab\ncd\n\né€x\n  y", "no newline", "\n\nend"] {
            let source = Source::from_raw(text);
            for offset in 0..=text.len() + 2 {
                assert_eq!(source.position(offset), scanned(text, offset), "{text:?} at {offset}");
            }
        }
    }
}
