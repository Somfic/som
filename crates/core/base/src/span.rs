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

    /// The file it was read from, if it was.
    pub fn path(&self) -> Option<&std::path::Path> {
        self.path.as_deref()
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

    /// Where the line it starts on starts: for something to go on a line of its own above it.
    pub fn line_before(&self) -> Span {
        let content = self.source.content();
        let start = content[..self.start_offset].rfind('\n').map_or(0, |i| i + 1);
        Span::from_range(start..start, self.source.clone())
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

/// Sources written once, however many spans are in them: a span is written as its source's
/// place in a table, which goes with what's written ([`sources::writing`], [`sources::reading`]).
pub mod sources {
    use super::{Position, Source, Span};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    /// The sources spans are read as being of, by their places.
    pub type Sources = Arc<[Arc<Source>]>;

    /// The table a thread writes places in, and those it knows of it.
    struct Writing {
        places: HashMap<usize, u32>,
        table: Arc<Mutex<Table>>,
    }

    #[derive(Default)]
    struct Table {
        places: HashMap<usize, u32>,
        sources: Vec<Arc<Source>>,
    }

    thread_local! {
        static WRITING: RefCell<Option<Writing>> = const { RefCell::new(None) };
        static READING: RefCell<Option<Sources>> = const { RefCell::new(None) };
    }

    /// A source, in the table: its path, if it has one, and its text.
    #[derive(Serialize, Deserialize)]
    pub struct Written {
        path: Option<PathBuf>,
        content: Arc<str>,
    }

    /// Runs `write`, in which spans and sources are written as places in a table; gives
    /// what it gave and the table.
    pub fn writing<T>(write: impl FnOnce() -> T) -> (T, Vec<Written>) {
        let table = Arc::default();
        let result = writing_in(&table, write);
        (result, written(&table))
    }

    /// [`writing`] of many things with one table for them all.
    #[derive(Default)]
    pub struct Writer {
        table: Arc<Mutex<Table>>,
    }

    impl Writer {
        /// Writes each of `items`, at once.
        pub fn each<T: Sync, R: Send>(&self, items: &[T], write: impl Fn(&T) -> R + Sync) -> Vec<R> {
            crate::parallel::map(items, |item| writing_in(&self.table, || write(item)))
        }

        /// The table, once everything is written.
        pub fn table(&self) -> Vec<Written> {
            written(&self.table)
        }
    }

    fn writing_in<T>(table: &Arc<Mutex<Table>>, write: impl FnOnce() -> T) -> T {
        let writing = Writing { places: HashMap::new(), table: table.clone() };
        WRITING.with(|w| *w.borrow_mut() = Some(writing));
        let result = write();
        WRITING.with(|w| w.borrow_mut().take());
        result
    }

    fn written(table: &Mutex<Table>) -> Vec<Written> {
        let table = table.lock().unwrap_or_else(|e| e.into_inner());
        (table.sources.iter())
            .map(|s| Written {
                path: s.path.clone(),
                content: s.content.clone(),
            })
            .collect()
    }

    /// Runs `read`, in which spans and sources are read from `table`'s places.
    pub fn reading<T>(table: Vec<Written>, read: impl FnOnce() -> T) -> T {
        reading_from(&made(table), read)
    }

    /// The sources of `table`, for [`reading_from`].
    pub fn made(table: Vec<Written>) -> Sources {
        table.into_iter().map(|w| Arc::new(Source::new(w.path, w.content))).collect()
    }

    /// Runs `read`, in which spans and sources are read from places in `sources`: on each of the
    /// threads that read parts of what was written together.
    pub fn reading_from<T>(sources: &Sources, read: impl FnOnce() -> T) -> T {
        reading_with(Some(sources.clone()), read)
    }

    /// What spans are read as being of now.
    pub(crate) fn now() -> Option<Sources> {
        READING.with(|r| r.borrow().clone())
    }

    pub(crate) fn reading_with<T>(sources: Option<Sources>, read: impl FnOnce() -> T) -> T {
        let outer = READING.with(|r| r.replace(sources));
        let result = read();
        READING.with(|r| *r.borrow_mut() = outer);
        result
    }

    fn place<E: serde::ser::Error>(source: &Arc<Source>) -> Result<u32, E> {
        WRITING.with(|w| {
            let mut w = w.borrow_mut();
            let w = w.as_mut().ok_or_else(|| E::custom("a source written outside `writing`"))?;
            // Its address, which is its alone while the table has it.
            let key = Arc::as_ptr(source) as usize;
            if let Some(&place) = w.places.get(&key) {
                return Ok(place);
            }
            let mut table = w.table.lock().unwrap_or_else(|e| e.into_inner());
            let table = &mut *table;
            let place = *table.places.entry(key).or_insert_with(|| {
                table.sources.push(source.clone());
                table.sources.len() as u32 - 1
            });
            w.places.insert(key, place);
            Ok(place)
        })
    }

    fn source<E: serde::de::Error>(place: u32) -> Result<Arc<Source>, E> {
        READING.with(|r| {
            let r = r.borrow();
            let sources = r.as_ref().ok_or_else(|| E::custom("a source read outside `reading`"))?;
            sources.get(place as usize).cloned().ok_or_else(|| E::custom("no such source"))
        })
    }

    impl Serialize for Span {
        fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            let place = place(&self.source)?;
            let at = (self.start.line, self.start.col, self.end.line, self.end.col);
            (place, self.start_offset, self.length, at).serialize(serializer)
        }
    }

    impl<'de> Deserialize<'de> for Span {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            let (place, start_offset, length, (sl, sc, el, ec)) =
                <(u32, usize, usize, (usize, usize, usize, usize))>::deserialize(deserializer)?;
            Ok(Span {
                start: Position::new(sl, sc),
                end: Position::new(el, ec),
                start_offset,
                length,
                source: source(place)?,
            })
        }
    }

    /// For `#[serde(with = "som_base::span::sources::list")]`: sources by their places.
    pub mod list {
        use super::*;

        pub fn serialize<S: Serializer>(list: &[Arc<Source>], s: S) -> Result<S::Ok, S::Error> {
            let places: Result<Vec<u32>, _> = list.iter().map(place).collect();
            places?.serialize(s)
        }

        pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Arc<Source>>, D::Error> {
            let places = Vec::<u32>::deserialize(d)?;
            places.into_iter().map(source).collect()
        }
    }
}
