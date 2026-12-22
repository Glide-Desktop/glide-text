use std::ops::Range;
use std::sync::Arc;

use iced::Task;
use iced::widget::operation;

use super::{App, Command, EDITOR, FIND_ID, Message, REPLACE_ID, Toggle};
use crate::document;
use crate::find::{self, Query};
use crate::history::Kind;
use crate::i18n::Key as Text;
use crate::syntax::{self, Marks};

#[derive(Debug, Clone, Default)]
pub struct FindBar {
    pub query: Query,
    pub replace: String,
    pub replacing: bool,
    pub found: Vec<Range<usize>>,
    pub current: Option<usize>,
    pub error: Option<String>,
    pub marks: Arc<Marks>,
    pub marked: u64,
    marked_for: Option<(u64, u64, Option<usize>)>,
    pub(super) revision: u64,
    pub(super) doc: u64,
}

const MARK_LIMIT: usize = 20_000;

impl App {
    pub(super) fn refresh_marks(&mut self) {
        let Some(doc) = self.docs.get(self.active) else { return };
        let Some(find) = &mut self.find else { return };
        let key = Some((doc.id, doc.revision, find.current));
        if find.marked_for == key && find.marked != 0 {
            return;
        }
        find.marked_for = key;
        let shown = &find.found[..find.found.len().min(MARK_LIMIT)];
        find.marks = Arc::new(syntax::marks(&doc.text, shown, find.current));
        self.marked += 1;
        find.marked = self.marked;
    }

    pub(super) fn open_find(&mut self, command: Command) -> Task<Message> {
        let selection = self
            .doc()
            .map(|doc| doc.text[doc.selected()].to_string())
            .filter(|text| !text.is_empty() && !text.contains('\n'));
        let find = self.find.get_or_insert_with(FindBar::default);
        find.replacing |= command == Command::Replace;
        if let Some(selection) = selection {
            find.query.text = selection;
            find.revision = u64::MAX;
        }
        self.goto = None;
        operation::focus(FIND_ID).chain(operation::select_all(FIND_ID))
    }

    pub(super) fn use_selection(&mut self) {
        let Some(text) = self.doc().map(|doc| doc.text[doc.selected()].to_string()).filter(|text| !text.is_empty())
        else {
            return;
        };
        let find = self.find.get_or_insert_with(FindBar::default);
        find.query.text = text;
        find.revision = u64::MAX;
    }

    pub(super) fn on_find(&mut self, message: Message) -> Task<Message> {
        let Some(find) = &mut self.find else { return Task::none() };
        match message {
            Message::FindInput(text) => {
                find.query.text = text;
                find.revision = u64::MAX;
                self.refresh_find();
                self.step_from_selection_start();
            }
            Message::ReplaceInput(text) => find.replace = text,
            Message::FindSubmit => self.step(!self.modifiers.shift()),
            Message::FindToggle(toggle) => {
                match toggle {
                    Toggle::Case => find.query.case = !find.query.case,
                    Toggle::Word => find.query.word = !find.query.word,
                    Toggle::Regex => find.query.regex = !find.query.regex,
                }
                find.revision = u64::MAX;
            }
            Message::ToggleReplace => {
                find.replacing = !find.replacing;
                if find.replacing {
                    return operation::focus(REPLACE_ID);
                }
            }
            Message::FindClose => {
                self.find = None;
                return operation::focus(EDITOR);
            }
            Message::ReplaceOne => self.replace_one(),
            Message::ReplaceAll => self.replace_all(),
            _ => {}
        }
        Task::none()
    }

    pub(super) fn refresh_find(&mut self) {
        let Some(doc) = self.docs.get(self.active) else { return };
        let Some(find) = &mut self.find else { return };
        if find.revision == doc.revision && find.doc == doc.id {
            return;
        }
        find.revision = doc.revision;
        find.doc = doc.id;
        match find.query.compile() {
            Ok(Some(pattern)) => {
                find.found = find::matches(&pattern, &doc.text);
                find.error = None;
            }
            Ok(None) => {
                find.found.clear();
                find.error = None;
            }
            Err(error) => {
                find.found.clear();
                find.error = Some(error);
            }
        }
        let selection = doc.selected();
        find.current = find.found.iter().position(|range| *range == selection);
    }

    fn step_from_selection_start(&mut self) {
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let Some(find) = &mut self.find else { return };
        let from = doc.selected().start;
        find.current = find::next(&find.found, from, true);
        if let Some(range) = find.current.and_then(|at| find.found.get(at)) {
            doc.place(range.clone());
        }
    }

    pub(super) fn step(&mut self, forward: bool) {
        self.refresh_find();
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let Some(find) = &mut self.find else { return };
        let selection = doc.selected();
        let from = if forward { selection.end } else { selection.start };
        find.current = find::next(&find.found, from, forward);
        if let Some(range) = find.current.and_then(|at| find.found.get(at)) {
            doc.place(range.clone());
        }
    }

    fn replace_one(&mut self) {
        self.refresh_find();
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let Some(find) = &self.find else { return };
        let Ok(Some(pattern)) = find.query.compile() else { return };
        let selection = doc.selected();
        if find.found.contains(&selection) {
            let replacement = find::replacement(&pattern, &find.query, &doc.text, &selection, &find.replace);
            let at = selection.start + replacement.len();
            doc.replace(selection, &replacement, Kind::Other);
            doc.place(at..at);
        }
        self.step(true);
    }

    fn replace_all(&mut self) {
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let Some(find) = &self.find else { return };
        let Ok(Some(pattern)) = find.query.compile() else { return };
        let (text, count) = find::replace_all(&pattern, &find.query, &doc.text, &find.replace);
        if count == 0 {
            return;
        }
        let caret = doc.selected().start.min(text.len());
        let whole = 0..doc.text.len();
        doc.replace(whole, &text, Kind::Other);
        doc.place(caret..caret);
        let message = format!("{}: {count}", Text::Replaced.text(self.lang));
        self.tell(message);
    }

    pub(super) fn place_line(&mut self, line: usize) {
        let Some(doc) = self.doc_mut() else { return };
        let line = line.min(doc.text.matches('\n').count());
        let start = document::offset(&doc.text, iced::widget::text_editor::Position { line, column: 0 });
        let end = doc.text[start..].find('\n').map_or(doc.text.len(), |at| start + at);
        doc.place(start..end);
    }

    pub(super) fn go_to(&mut self) -> Task<Message> {
        let Some(input) = self.goto.take() else { return Task::none() };
        let mut parts = input.trim().split([':', ',', ' ']).filter(|part| !part.is_empty());
        let line = parts.next().and_then(|part| part.parse::<usize>().ok());
        let column = parts.next().and_then(|part| part.parse::<usize>().ok()).unwrap_or(1);
        if let (Some(line), Some(doc)) = (line, self.doc_mut()) {
            let line_index = line.saturating_sub(1).min(doc.text.matches('\n').count());
            let start =
                document::offset(&doc.text, iced::widget::text_editor::Position { line: line_index, column: 0 });
            let end = doc.text[start..].find('\n').map_or(doc.text.len(), |at| start + at);
            let at = doc.text[start..end]
                .char_indices()
                .nth(column.saturating_sub(1))
                .map_or(end, |(index, _)| start + index);
            doc.place(at..at);
        }
        operation::focus(EDITOR)
    }

    #[must_use]
    pub(crate) fn find_label(&self) -> String {
        let Some(find) = &self.find else { return String::new() };
        if let Some(error) = &find.error {
            return error.clone();
        }
        if find.query.text.is_empty() {
            return String::new();
        }
        if find.found.is_empty() {
            return Text::NoMatches.text(self.lang).to_string();
        }
        let total =
            if find.found.len() >= find::LIMIT { format!("{}+", find::LIMIT) } else { find.found.len().to_string() };
        match find.current {
            Some(at) => format!("{} {} {total}", at + 1, Text::Of.text(self.lang)),
            None => total,
        }
    }
}
