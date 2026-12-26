mod codec;
#[cfg(test)]
mod tests;

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::SystemTime;

use glide_sdk::widget::EditorContent as Content;
use iced::widget::text_editor::{Action, Cursor, Edit, Position};

use crate::detect;
use crate::history::{Diff, History, Kind};
use crate::syntax::{self, Language, Lines};

pub use codec::{
    Decoded, Encoding, Ending, LoadError, MAX_BYTES, damaged_utf8, decode, encode, fits, modified, read, write,
};

const LARGE: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Trust {
    #[default]
    Sure,
    DamagedUtf8,
}

impl Trust {
    #[must_use]
    pub const fn of(suspect: bool) -> Self {
        if suspect { Self::DamagedUtf8 } else { Self::Sure }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hazard {
    Convert,
    Suspect,
}

#[must_use]
pub fn mirror(content: &Content) -> String {
    let mut text = String::new();
    for (index, line) in content.lines().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        text.push_str(&line.text);
    }
    text
}

#[must_use]
pub fn position(text: &str, offset: usize) -> Position {
    let offset = text.floor_char_boundary(offset);
    let before = &text[..offset];
    let line = before.matches('\n').count();
    let column = offset - before.rfind('\n').map_or(0, |at| at + 1);
    Position { line, column }
}

#[must_use]
pub fn offset(text: &str, position: Position) -> usize {
    let mut start = 0;
    for _ in 0..position.line {
        match text[start..].find('\n') {
            Some(at) => start += at + 1,
            None => return text.len(),
        }
    }
    let end = text[start..].find('\n').map_or(text.len(), |at| start + at);
    let mut at = (start + position.column).min(end);
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

#[must_use]
pub fn selection(cursor: Cursor, text: &str) -> Range<usize> {
    let caret = offset(text, cursor.position);
    let anchor = cursor.selection.map_or(caret, |anchor| offset(text, anchor));
    caret.min(anchor)..caret.max(anchor)
}

pub struct Document {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub untitled: usize,
    pub content: Content,
    pub text: String,
    pub detected: Language,
    pub pinned: Option<Language>,
    pub encoding: Encoding,
    pub bom: bool,
    pub ending: Ending,
    pub trust: Trust,
    pub history: History,
    pub saved: u64,
    pub disk: Option<SystemTime>,
    pub changed_on_disk: bool,
    pub lines: Arc<Lines>,
    pub paint: u64,
    pub revision: u64,
    pub highlighted: u64,
    pub detect_pending: bool,
    pub draft: Option<PathBuf>,
    pub drafted: Arc<AtomicU64>,
    counted: std::cell::Cell<(u64, usize)>,
}

impl Document {
    #[must_use]
    pub fn new(id: u64, untitled: usize) -> Self {
        Self {
            id,
            path: None,
            untitled,
            content: Content::new(),
            text: String::new(),
            detected: Language::Plain,
            pinned: None,
            encoding: Encoding::Utf8,
            bom: false,
            ending: Ending::Lf,
            trust: Trust::Sure,
            history: History::default(),
            saved: 0,
            disk: None,
            changed_on_disk: false,
            lines: Arc::new(vec![Vec::new()]),
            paint: 0,
            revision: 0,
            highlighted: u64::MAX,
            detect_pending: false,
            draft: None,
            drafted: Arc::new(AtomicU64::new(u64::MAX)),
            counted: std::cell::Cell::new((u64::MAX, 0)),
        }
    }

    #[must_use]
    pub fn open(id: u64, path: PathBuf, decoded: Decoded) -> Self {
        let mut document = Self::new(id, 0);
        document.disk = decoded.disk;
        document.detected = detect::detect(Some(&path), &decoded.text);
        document.path = Some(path);
        document.set_text(decoded.text);
        document.encoding = decoded.encoding;
        document.bom = decoded.bom;
        document.ending = decoded.ending;
        document.trust = Trust::of(decoded.suspect);
        document
    }

    pub fn set_text(&mut self, text: String) {
        self.content = Content::with_text(&text);
        self.lines = Arc::new(vec![Vec::new(); text.matches('\n').count() + 1]);
        self.text = text;
        self.paint += 1;
        self.revision += 1;
    }

    #[must_use]
    pub fn language(&self) -> Language {
        self.pinned.unwrap_or(self.detected)
    }

    #[must_use]
    pub fn table_delimiter(&self) -> Option<char> {
        match self.path.as_deref()?.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "csv" => Some(','),
            "tsv" => Some('\t'),
            _ => None,
        }
    }

    #[must_use]
    pub fn previewable(&self) -> bool {
        self.language() == Language::Markdown || self.table_delimiter().is_some()
    }

    #[must_use]
    pub fn dirty(&self) -> bool {
        self.history.generation() != self.saved
    }

    #[must_use]
    pub fn name(&self, untitled: &str) -> String {
        match &self.path {
            Some(path) => {
                path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
            }
            None if self.untitled > 1 => format!("{untitled} {}", self.untitled),
            None => untitled.to_string(),
        }
    }

    #[must_use]
    pub fn cursor(&self) -> Cursor {
        self.content.cursor()
    }

    #[must_use]
    pub fn selected(&self) -> Range<usize> {
        selection(self.cursor(), &self.text)
    }

    #[must_use]
    pub fn has_selection(&self) -> bool {
        let cursor = self.cursor();
        cursor.selection.is_some_and(|anchor| anchor != cursor.position)
    }

    #[must_use]
    pub fn column(&self) -> usize {
        let Position { line, column } = self.cursor().position;
        let Some(line) = self.content.line(line) else { return 0 };
        line.text[..line.text.floor_char_boundary(column)].chars().count()
    }

    #[must_use]
    pub(crate) const fn resting(&self) -> bool {
        !self.detect_pending || self.text.len() <= LARGE
    }

    pub fn perform(&mut self, action: Action) -> bool {
        let kind = match &action {
            Action::Edit(Edit::Insert(c)) if !c.is_whitespace() || *c == ' ' => Kind::Typing,
            Action::Edit(Edit::Backspace | Edit::Delete) if self.cursor().selection.is_none() => Kind::Deleting,
            Action::Edit(_) => Kind::Other,
            _ => {
                if matches!(action, Action::Click(_) | Action::Move(_) | Action::Select(_)) {
                    self.history.seal();
                }
                self.content.perform(action);
                return false;
            }
        };
        let before = self.cursor();
        self.content.perform(action);
        self.sync(before, kind)
    }

    fn sync(&mut self, before: Cursor, kind: Kind) -> bool {
        let text = mirror(&self.content);
        let after = self.cursor();
        let Some(diff) = self.history.record(&self.text, &text, before, after, kind) else { return false };
        self.shift(&diff, &text);
        self.text = text;
        self.revision += 1;
        self.detect_pending = true;
        true
    }

    fn shift(&mut self, diff: &Diff, new: &str) {
        let line = self.text[..diff.start].matches('\n').count();
        let removed = self.text[diff.start..diff.old_end].matches('\n').count();
        let added = new[diff.start..diff.new_end].matches('\n').count();
        if removed != added {
            self.lines = Arc::new(syntax::shift(&self.lines, line + 1, removed, added));
            self.paint += 1;
        } else if removed == 0 && self.lines.get(line).is_some_and(|spans| !spans.is_empty()) {
            let first = self.text[..diff.start].rfind('\n').map_or(0, |at| at + 1);
            let spans = &mut Arc::make_mut(&mut self.lines)[line];
            syntax::nudge(spans, diff.start - first, diff.old_end - first, diff.new_end - first);
            self.paint += 1;
        }
    }

    fn select(&mut self, range: Range<usize>) {
        let start = position(&self.text, range.start);
        let end = position(&self.text, range.end);
        self.content.move_to(Cursor { position: end, selection: (range.start != range.end).then_some(start) });
    }

    pub fn place(&mut self, range: Range<usize>) {
        self.history.seal();
        self.select(range);
    }

    fn splice(&mut self, range: Range<usize>, with: &str) {
        self.select(range.clone());
        if with.is_empty() {
            if !range.is_empty() {
                self.content.perform(Action::Edit(Edit::Delete));
            }
        } else {
            self.content.perform(Action::Edit(Edit::Paste(Arc::new(with.to_string()))));
        }
    }

    pub fn replace(&mut self, range: Range<usize>, with: &str, kind: Kind) -> bool {
        let before = self.cursor();
        self.splice(range, with);
        self.sync(before, kind)
    }

    pub fn undo(&mut self) -> bool {
        let Some(step) = self.history.undo() else { return false };
        let (range, text, cursor) = (step.range, step.text.to_string(), step.cursor);
        self.restore(range, &text, cursor)
    }

    pub fn redo(&mut self) -> bool {
        let Some(step) = self.history.redo() else { return false };
        let (range, text, cursor) = (step.range, step.text.to_string(), step.cursor);
        self.restore(range, &text, cursor)
    }

    fn restore(&mut self, range: Range<usize>, with: &str, cursor: Cursor) -> bool {
        self.splice(range, with);
        let text = mirror(&self.content);
        if let Some(diff) = crate::history::diff(&self.text, &text) {
            self.shift(&diff, &text);
        }
        self.text = text;
        self.content.move_to(cursor);
        self.revision += 1;
        self.detect_pending = true;
        true
    }

    pub fn reload(&mut self, decoded: &Decoded) {
        let before = self.cursor();
        let whole = 0..self.text.len();
        self.splice(whole, &decoded.text);
        self.sync(before, Kind::Other);
        let at = offset(&self.text, before.position);
        self.select(at..at);
        self.encoding = decoded.encoding;
        self.bom = decoded.bom;
        self.ending = decoded.ending;
        self.trust = Trust::of(decoded.suspect);
        self.history.seal();
        self.saved = self.history.generation();
        self.disk = decoded.disk;
        self.changed_on_disk = false;
    }

    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        encode(&self.text, self.encoding, self.bom, self.ending)
    }

    #[must_use]
    pub fn hazard(&self) -> Option<Hazard> {
        if !fits(&self.text, self.encoding) {
            Some(Hazard::Convert)
        } else if self.trust == Trust::DamagedUtf8 && self.encoding == Encoding::Latin1 {
            Some(Hazard::Suspect)
        } else {
            None
        }
    }

    pub fn accept(&mut self, hazard: Hazard) {
        if hazard == Hazard::Convert {
            self.encoding = Encoding::Utf8;
        }
        self.trust = Trust::Sure;
    }

    pub fn save_point(&mut self) -> u64 {
        self.history.seal();
        self.history.generation()
    }

    pub fn mark_saved(&mut self, path: PathBuf, disk: SystemTime) {
        if self.path.as_ref() != Some(&path) && self.pinned.is_none() {
            self.detected = detect::detect(Some(&path), &self.text);
            self.highlighted = u64::MAX;
        }
        self.path = Some(path);
        self.history.seal();
        self.saved = self.history.generation();
        self.disk = Some(disk);
        self.changed_on_disk = false;
    }

    pub(crate) fn redetect(&mut self) -> bool {
        self.detect_pending = false;
        if self.pinned.is_some() {
            return false;
        }
        let language = detect::detect(self.path.as_deref(), &self.text);
        if language == self.detected {
            return false;
        }
        self.detected = language;
        self.highlighted = u64::MAX;
        true
    }

    pub fn install(&mut self, revision: u64, language: Language, lines: Lines) {
        if language != self.language() || (revision < self.highlighted && self.highlighted != u64::MAX) {
            return;
        }
        self.highlighted = revision;
        self.lines = Arc::new(lines);
        self.paint += 1;
    }

    #[must_use]
    pub fn stale(&self) -> bool {
        self.highlighted != self.revision
    }

    #[must_use]
    pub fn words(&self) -> usize {
        let (revision, words) = self.counted.get();
        if revision == self.revision || (revision != u64::MAX && !self.resting()) {
            return words;
        }
        let words = self.text.split_whitespace().count();
        self.counted.set((self.revision, words));
        words
    }
}
