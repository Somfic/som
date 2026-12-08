//! Tables in boxes, laid out together so that their columns line up: each column as wide as
//! what's in it, at least its `min`, and as wide in every table that has one of its `key`. What's
//! left of the width goes to the columns that grow, the same in every table, up to as wide as
//! they'd be.
//!
//! ```text
//!   ╭─ functions ───────────────────────╮
//!   │      own            calls  name   │
//!   ├───────────────────────────────────┤
//!   │   1.2 ms  50.0%  ██     1  main   │
//!   ╰───────────────────────────────────╯
//! ```

use std::collections::HashMap;
use std::fmt::Write;

use crate::style::{dim, surface};
use crate::text::{clip, width};

/// How much wider a table is in its box: a side and a space on each.
const BORDER: usize = 4;

pub enum Align {
    Left,
    Right,
}

pub struct Column {
    /// Columns of the same key are as wide in every table.
    key: &'static str,
    header: String,
    align: Align,
    min: usize,
    /// Columns that grow, by how much before others: the first, then the next.
    grow: Option<(u8, usize)>,
    /// The spaces before it.
    gap: usize,
}

impl Column {
    /// As wide as what's in it.
    pub fn new(key: &'static str, header: impl Into<String>, align: Align) -> Self {
        Column { key, header: header.into(), align, min: 0, grow: None, gap: 2 }
    }

    /// At least `min` wide, and wider as there's room, up to `max`, before the columns of a
    /// lower `priority`.
    pub fn grows(mut self, min: usize, max: usize, priority: u8) -> Self {
        self.min = min;
        self.grow = Some((priority, max.max(min)));
        self
    }

    pub fn min(mut self, min: usize) -> Self {
        self.min = min;
        self
    }

    pub fn gap(mut self, gap: usize) -> Self {
        self.gap = gap;
        self
    }
}

pub enum Cell {
    /// As it is, aligned as its column is.
    Text(String),
    /// Drawn to its column's width: as wide as it'd like to be, `usize::MAX` if as wide as its
    /// column goes, and how it's drawn.
    Fit(usize, Box<dyn Fn(usize) -> String>),
    /// From its column to the end of the row, past the rest.
    Rest(String),
}

impl Cell {
    pub fn text(text: impl Into<String>) -> Self {
        Cell::Text(text.into())
    }

    pub fn fit(natural: usize, draw: impl Fn(usize) -> String + 'static) -> Self {
        Cell::Fit(natural, Box::new(draw))
    }

    fn natural(&self) -> usize {
        match self {
            Cell::Text(text) => width(text),
            Cell::Fit(natural, _) => *natural,
            Cell::Rest(_) => 0,
        }
    }
}

pub struct Table {
    /// On the left of its top edge.
    pub title: String,
    pub columns: Vec<Column>,
    /// Each row's cells, by column: fewer than there are columns leaves the rest empty.
    pub rows: Vec<Vec<Cell>>,
}

/// The tables, each in a box after an empty line, as wide as `width` if there's one, or as their
/// widest row.
pub fn render(tables: &[Table], width: Option<usize>) -> String {
    let inner = width.map(|width| width.saturating_sub(BORDER));
    let widths = layout(tables, inner);
    let mut out = String::new();
    for table in tables {
        let header: Vec<Cell> = table.columns.iter().map(|column| Cell::Text(column.header.clone())).collect();
        let header = dim(row(&table.columns, &widths, &header).trim_end());
        let rows: Vec<String> =
            (table.rows.iter()).map(|cells| row(&table.columns, &widths, cells).trim_end().to_string()).collect();
        // The header apart from the rows.
        let parts = match rows.is_empty() {
            true => vec![vec![header]],
            false => vec![vec![header], rows],
        };
        out.push('\n');
        out += &boxed(&table.title, &parts, "", width);
    }
    out
}

/// `table`'s rows laid out as `render` lays them out in a box `width` wide, if there's one, without
/// its header or box: for a box of one's own, `boxed`.
pub fn rows(table: &Table, width: Option<usize>) -> Vec<String> {
    let widths = layout(std::slice::from_ref(table), width.map(|width| width.saturating_sub(BORDER)));
    (table.rows.iter()).map(|cells| row(&table.columns, &widths, cells).trim_end().to_string()).collect()
}

/// `parts`, each a run of lines, in a box with a line between each, as wide as `width` if
/// there's one, or as its widest line: with `title` on the left of its top edge and `footer` on
/// the left of its bottom edge, if they're not empty. Lines too wide for it are cut.
pub fn boxed(title: &str, parts: &[Vec<String>], footer: &str, width: Option<usize>) -> String {
    let inner = width.map(|width| width.saturating_sub(BORDER)).unwrap_or_else(|| {
        (parts.iter().flatten())
            .map(|line| self::width(line))
            .chain([self::width(title) + 2, self::width(footer) + 2])
            .max()
            .unwrap_or(0)
    });
    let across = |n: usize| surface("─".repeat(n));
    // A title or footer on the left, a dash in from the corner.
    let edge = |left: &str, said: &str, right: &str| {
        let said = match said.is_empty() {
            true => String::new(),
            false => format!(" {} ", clip(said, inner.saturating_sub(2))),
        };
        let lead = usize::from(!said.is_empty());
        let rule = (inner + 2).saturating_sub(self::width(&said) + lead);
        format!("{}{}{said}{}{}\n", surface(left), across(lead), across(rule), surface(right))
    };
    let mut out = edge("╭", title, "╮");
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            let _ = writeln!(out, "{}{}{}", surface("├"), across(inner + 2), surface("┤"));
        }
        for line in part {
            let line = clip(line, inner);
            let pad = inner.saturating_sub(self::width(&line));
            let _ = writeln!(out, "{} {line}{} {}", surface("│"), " ".repeat(pad), surface("│"));
        }
    }
    out + &edge("╰", footer, "╯")
}


/// How wide each column of each table is, in `width`, if there's one.
fn layout(tables: &[Table], width: Option<usize>) -> HashMap<&'static str, usize> {
    let mut widths = HashMap::<&'static str, usize>::new();
    // Each as wide as the widest of it in any table, or as narrow as it goes if it grows.
    let mut wants = HashMap::<&'static str, usize>::new();
    for table in tables {
        for (i, column) in table.columns.iter().enumerate() {
            let natural = (table.rows.iter())
                .filter_map(|row| row.get(i))
                .map(Cell::natural)
                .chain([self::width(&column.header), column.min])
                .max()
                .unwrap_or(0);
            let (now, want) = match column.grow {
                Some((_, max)) => (column.min, natural.min(max).max(column.min)),
                None => (natural, natural),
            };
            let at = widths.entry(column.key).or_default();
            *at = (*at).max(now);
            let at = wants.entry(column.key).or_default();
            *at = (*at).max(want);
        }
    }
    // What's left in the fullest table, for the columns that grow. The first column's gap is
    // the box's edge, not a space between two.
    let used = |widths: &HashMap<&'static str, usize>, table: &Table| -> usize {
        let gaps = table.columns.iter().skip(1).map(|column| column.gap).sum::<usize>();
        gaps + table.columns.iter().map(|column| widths[column.key]).sum::<usize>()
    };
    let mut growing: Vec<(&'static str, u8)> = (tables.iter())
        .flat_map(|table| &table.columns)
        .filter_map(|column| column.grow.map(|(priority, _)| (column.key, priority)))
        .collect();
    growing.sort_by_key(|&(key, priority)| (std::cmp::Reverse(priority), key));
    growing.dedup();
    for (key, _) in growing {
        let room = match width {
            Some(width) => (tables.iter())
                .filter(|table| table.columns.iter().any(|column| column.key == key))
                .map(|table| width.saturating_sub(used(&widths, table)))
                .min()
                .unwrap_or(0),
            None => usize::MAX,
        };
        let now = widths[key];
        widths.insert(key, now + wants[key].saturating_sub(now).min(room));
    }
    widths
}

fn row(columns: &[Column], widths: &HashMap<&'static str, usize>, cells: &[Cell]) -> String {
    let mut out = String::new();
    for (i, column) in columns.iter().enumerate() {
        let width = widths[column.key];
        if i > 0 {
            out.push_str(&" ".repeat(column.gap));
        }
        let text = match cells.get(i) {
            None => String::new(),
            Some(Cell::Rest(text)) => {
                out.push_str(text);
                break;
            }
            Some(Cell::Text(text)) => text.clone(),
            Some(Cell::Fit(_, draw)) => draw(width),
        };
        let pad = " ".repeat(width.saturating_sub(self::width(&text)));
        match column.align {
            Align::Left => {
                out.push_str(&text);
                out.push_str(&pad);
            }
            Align::Right => {
                out.push_str(&pad);
                out.push_str(&text);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::strip_ansi;

    fn table(cells: &[&str]) -> Table {
        Table {
            title: "t".into(),
            columns: vec![
                Column::new("time", "time", Align::Right),
                Column::new("bar", "", Align::Left).grows(4, 20, 1),
                Column::new("name", "name", Align::Left),
            ],
            rows: cells
                .iter()
                .map(|&cell| vec![Cell::text("1 ms"), Cell::fit(usize::MAX, |w| "#".repeat(w)), Cell::text(cell)])
                .collect(),
        }
    }

    #[test]
    fn columns_line_up_across_tables() {
        let tables = [table(&["short"]), table(&["a longer name"])];
        let widths = layout(&tables, Some(40));
        assert_eq!(widths["name"], 13);
        // Grown into what's left beside the widest: 40 - 4 - (2 + 13) - 2.
        assert_eq!(widths["bar"], 19);
    }

    #[test]
    fn growing_stops_at_its_widest() {
        assert_eq!(layout(&[table(&["name"])], Some(200))["bar"], 20);
        assert_eq!(layout(&[table(&["name"])], None)["bar"], 20);
    }

    #[test]
    fn growing_stops_at_the_edge() {
        assert_eq!(layout(&[table(&["name"])], Some(10))["bar"], 4);
    }

    #[test]
    fn tables_are_boxed_and_aligned() {
        let text = strip_ansi(&render(&[table(&["x"])], None));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[1], format!("╭─ t {}╮", "─".repeat(30)));
        assert_eq!(lines[2], format!("│ time{}name │", " ".repeat(24)));
        assert_eq!(lines[4], "│ 1 ms  ####################  x    │");
        assert_eq!(lines[5], format!("╰{}╯", "─".repeat(34)));
    }
}
