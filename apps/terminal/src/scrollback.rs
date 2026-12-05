//! BL524: bounded history ring. Characters are stored once per column; style
//! changes (including OSC 8 URLs) are stored once per run, not in every cell.
use crate::term::{Cell, SharedText};
use std::collections::{vec_deque, VecDeque};

#[derive(Debug)]
struct StyleRun {
    start: usize,
    style: Cell,
}
#[derive(Debug)]
struct Extra {
    column: usize,
    suffix: Option<SharedText>,
    continuation: bool,
}
#[derive(Debug)]
pub struct Line {
    chars: Box<[char]>,
    styles: Box<[StyleRun]>,
    extras: Box<[Extra]>,
}
impl Line {
    fn from_cells(cells: &[Cell]) -> Self {
        let mut chars = Vec::with_capacity(cells.len());
        let mut styles = Vec::new();
        let mut extras = Vec::new();
        let mut previous: Option<&Cell> = None;
        for (start, cell) in cells.iter().enumerate() {
            chars.push(cell.ch);
            if cell.suffix.is_some() || cell.continuation {
                extras.push(Extra {
                    column: start,
                    suffix: cell.suffix.clone(),
                    continuation: cell.continuation,
                });
            }
            // Plain text is the hot path: avoid four derived equality calls
            // per cell (notably Option<String>) when there are no attributes.
            let plain = matches!(
                (cell.fg, cell.bg, cell.bold, &cell.hyperlink_url),
                (None, None, false, None)
            );
            if plain {
                if previous.is_some() {
                    styles.push(StyleRun {
                        start,
                        style: Cell::default(),
                    });
                    previous = None;
                }
            } else {
                let changed = previous.is_none_or(|last| {
                    cell.fg != last.fg
                        || cell.bg != last.bg
                        || cell.bold != last.bold
                        || cell.hyperlink_url.as_deref() != last.hyperlink_url.as_deref()
                });
                if changed {
                    let mut style = cell.clone();
                    style.ch = ' ';
                    style.suffix = None;
                    style.continuation = false;
                    styles.push(StyleRun { start, style });
                }
                previous = Some(cell);
            }
        }
        Self {
            chars: chars.into_boxed_slice(),
            styles: styles.into_boxed_slice(),
            extras: extras.into_boxed_slice(),
        }
    }
    pub fn text(&self) -> String {
        if self.extras.is_empty() {
            return self.chars.iter().collect();
        }
        let mut text = String::new();
        let mut extras = self.extras.iter().peekable();
        for (column, ch) in self.chars.iter().enumerate() {
            if extras.peek().is_some_and(|e| e.column == column) {
                let extra = extras.next().unwrap();
                if extra.continuation {
                    continue;
                }
                text.push(*ch);
                text.push_str(extra.suffix.as_deref().unwrap_or(""));
            } else {
                text.push(*ch);
            }
        }
        text
    }
    pub fn iter(&self) -> impl Iterator<Item = Cell> + '_ {
        let mut runs = self.styles.iter().peekable();
        let mut extras = self.extras.iter().peekable();
        let mut style = Cell::default();
        self.chars.iter().enumerate().map(move |(index, &ch)| {
            if runs.peek().is_some_and(|r| r.start == index) {
                style = runs.next().unwrap().style.clone();
            }
            let extra = if extras.peek().is_some_and(|e| e.column == index) {
                extras.next()
            } else {
                None
            };
            Cell {
                ch,
                suffix: extra.and_then(|e| e.suffix.clone()),
                continuation: extra.is_some_and(|e| e.continuation),
                ..style.clone()
            }
        })
    }
    #[cfg(test)]
    fn heap_bytes(&self) -> usize {
        self.chars.len() * std::mem::size_of::<char>()
            + self.styles.len() * std::mem::size_of::<StyleRun>()
            + self.extras.len() * std::mem::size_of::<Extra>()
    }
}

#[derive(Debug)]
pub struct Scrollback {
    lines: VecDeque<Line>,
    limit: usize,
}
impl Scrollback {
    pub fn new(limit: usize) -> Self {
        Self {
            lines: VecDeque::new(),
            limit,
        }
    }
    pub fn len(&self) -> usize {
        self.lines.len()
    }
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
    pub fn get(&self, index: usize) -> Option<&Line> {
        self.lines.get(index)
    }
    pub fn iter(&self) -> vec_deque::Iter<'_, Line> {
        self.lines.iter()
    }
    pub fn push_back(&mut self, cells: Vec<Cell>) {
        self.push_row(&cells);
    }
    pub fn push_row(&mut self, cells: &[Cell]) {
        if self.limit == 0 {
            return;
        }
        // Evict BEFORE inserting: a saturated ring never grows for a temporary
        // (limit + 1) entry and always retains exactly the newest `limit` rows.
        while self.lines.len() >= self.limit {
            self.lines.pop_front();
        }
        self.lines.push_back(Line::from_cells(cells));
    }
    pub fn set_limit(&mut self, limit: usize) -> usize {
        if limit == self.limit {
            return 0;
        }
        let removed = self.lines.len().saturating_sub(limit);
        self.lines.drain(..removed);
        if limit < self.limit {
            self.lines.shrink_to_fit();
        }
        self.limit = limit;
        removed
    }
    /// Retained Rust allocation bytes, including ring capacity and URL payloads.
    /// RSS is measured independently in the isolated BL524 performance test.
    #[cfg(test)]
    pub fn retained_bytes(&self) -> usize {
        let mut seen = std::collections::HashSet::new();
        let shared = self
            .lines
            .iter()
            .flat_map(|line| {
                line.styles
                    .iter()
                    .filter_map(|r| r.style.hyperlink_url.as_ref())
                    .chain(line.extras.iter().filter_map(|e| e.suffix.as_ref()))
            })
            .map(|text| text.allocation())
            .filter(|(ptr, _)| seen.insert(*ptr))
            .map(|(_, bytes)| bytes)
            .sum::<usize>();
        std::mem::size_of::<Self>()
            + self.lines.capacity() * std::mem::size_of::<Line>()
            + self.lines.iter().map(Line::heap_bytes).sum::<usize>()
            + shared
    }
}
impl<'a> IntoIterator for &'a Scrollback {
    type Item = &'a Line;
    type IntoIter = vec_deque::Iter<'a, Line>;
    fn into_iter(self) -> Self::IntoIter {
        self.lines.iter()
    }
}
