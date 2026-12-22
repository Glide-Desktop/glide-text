use std::path::Path;

use iced::Task;
use iced::widget::operation;

use super::{After, App, Command, DialogKind, EDITOR, Message};
use crate::document::Document;

const CLOSED_KEPT: usize = 20;

fn unsaved(doc: &Document) -> bool {
    doc.dirty() && (doc.path.is_some() || !doc.text.is_empty())
}

impl App {
    pub(super) fn take_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub(super) fn next_untitled(&self) -> usize {
        (1..=self.docs.len() + 1)
            .find(|number| !self.docs.iter().any(|doc| doc.path.is_none() && doc.untitled == *number))
            .unwrap_or(1)
    }

    pub(super) fn new_document(&mut self) {
        let id = self.take_id();
        let doc = Document::new(id, self.next_untitled());
        let at = if self.docs.is_empty() { 0 } else { self.active + 1 };
        self.docs.insert(at, doc);
        self.active = at;
    }

    #[must_use]
    pub(crate) fn tab_label(&self, doc: &Document) -> String {
        let name = self.doc_name(doc);
        let twin = |other: &Document| other.id != doc.id && other.path.is_some() && self.doc_name(other) == name;
        let folder = doc.path.as_deref().and_then(Path::parent).and_then(Path::file_name);
        match folder {
            Some(folder) if self.docs.iter().any(twin) => format!("{name} — {}", folder.to_string_lossy()),
            _ => name,
        }
    }

    pub(super) fn select(&mut self, index: usize) {
        if index < self.docs.len() {
            self.active = index;
            self.goto = None;
        }
    }

    pub(super) fn move_tab(&mut self, from: usize, to: usize) {
        let to = to.min(self.docs.len().saturating_sub(1));
        if from != to && from < self.docs.len() {
            let doc = self.docs.remove(from);
            self.docs.insert(to, doc);
            self.active = to;
        }
    }

    pub(super) fn close_group(&mut self, command: Command, target: Option<u64>) -> Task<Message> {
        let at = target.and_then(|id| self.index_of(id));
        let ids = self
            .docs
            .iter()
            .enumerate()
            .filter(|(index, doc)| match command {
                Command::CloseOthers => Some(*index) != at,
                Command::CloseRight => at.is_some_and(|at| *index > at),
                Command::CloseSaved => !doc.dirty(),
                _ => true,
            })
            .map(|(_, doc)| doc.id)
            .collect();
        self.close_many(ids)
    }

    pub(super) fn reopen_closed(&mut self) -> Task<Message> {
        while let Some(path) = self.closed.pop() {
            if path.is_file() && !self.docs.iter().any(|doc| doc.path.as_deref() == Some(&path)) {
                return self.open_path(path);
            }
        }
        Task::none()
    }

    pub(super) fn cycle_tab(&mut self, command: Command) {
        let count = self.docs.len();
        if count > 1 {
            let next =
                if command == Command::NextTab { (self.active + 1) % count } else { (self.active + count - 1) % count };
            self.select(next);
        }
    }

    pub(super) fn close_many(&mut self, ids: Vec<u64>) -> Task<Message> {
        let dirty: Vec<u64> =
            self.docs.iter().filter(|doc| ids.contains(&doc.id) && unsaved(doc)).map(|doc| doc.id).collect();
        if ids.is_empty() {
            return Task::none();
        }
        self.batch = ids;
        if dirty.is_empty() {
            return self.finish(After::Close);
        }
        self.show(DialogKind::Unsaved { docs: dirty, then: After::Close })
    }

    pub(super) fn request_window_close(&mut self) -> Task<Message> {
        if self.primary.is_some()
            && self.prefs.restore_session
            && self.save_session().is_some_and(|saving| saving.join().unwrap_or(false))
        {
            return iced::exit();
        }
        let dirty: Vec<u64> = self.docs.iter().filter(|doc| unsaved(doc)).map(|doc| doc.id).collect();
        if dirty.is_empty() {
            return self.finish(After::Window);
        }
        self.show(DialogKind::Unsaved { docs: dirty, then: After::Window })
    }

    pub(super) fn finish(&mut self, after: After) -> Task<Message> {
        match after {
            After::Close => {
                let kept = self.doc().map(|doc| doc.id);
                let was = self.active;
                for id in std::mem::take(&mut self.batch) {
                    let Some(index) = self.index_of(id) else { continue };
                    // Edits typed while a background save ran keep the tab and its draft open.
                    if unsaved(&self.docs[index]) {
                        continue;
                    }
                    let doc = self.docs.remove(index);
                    if let Some(draft) = doc.draft {
                        let _ = std::fs::remove_file(draft);
                    }
                    if let Some(path) = doc.path {
                        self.closed.retain(|known| *known != path);
                        self.closed.push(path);
                    }
                }
                let extra = self.closed.len().saturating_sub(CLOSED_KEPT);
                self.closed.drain(..extra);
                self.hovered_tab = None;
                if self.docs.is_empty() {
                    self.new_document();
                }
                self.active = kept.and_then(|id| self.index_of(id)).unwrap_or_else(|| was.min(self.docs.len() - 1));
                self.goto = None;
                operation::focus(EDITOR)
            }
            After::Window => {
                if let Some(saving) = self.save_session() {
                    let _ = saving.join();
                }
                iced::exit()
            }
        }
    }
}
