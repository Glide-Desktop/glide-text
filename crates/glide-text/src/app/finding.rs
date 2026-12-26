use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use iced::widget::operation;

use super::system::{blocking, tilde};
use super::{App, EDITOR, FinderMessage, Message};
use crate::find::Query;
use crate::finder::{self, Finder};
use crate::i18n::Key as Text;

pub(crate) const FINDER_ID: &str = "glide-text-finder";

impl App {
    fn finder_root(&self) -> Option<PathBuf> {
        self.tree
            .as_ref()
            .map(|tree| tree.root.clone())
            .or_else(|| self.doc()?.path.as_deref()?.parent().map(Path::to_path_buf))
    }

    pub(super) fn open_finder(&mut self, mode: finder::Mode) -> Task<Message> {
        let root = self.finder_root();
        if mode == finder::Mode::Search && root.is_none() {
            self.tell(Text::NeedFolder.text(self.lang).to_string());
            return Task::none();
        }
        let generation = self.finder_latest.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        let mut opened = Finder::new(mode, root.clone(), generation);
        let task = match (mode, root) {
            (finder::Mode::Symbols, _) => {
                if let Some(doc) = self.doc() {
                    opened.fill(finder::symbols(doc.language(), &doc.text));
                } else {
                    opened.fill(Vec::new());
                }
                Task::none()
            }
            (finder::Mode::Files, Some(root)) => {
                let hidden = self.prefs.hidden_files;
                let latest = Arc::clone(&self.finder_latest);
                blocking(
                    move || finder::index(&root, hidden, generation, &latest),
                    move |entries| Message::Finder(FinderMessage::Filled(generation, entries)),
                )
            }
            (finder::Mode::Files, None) => {
                let loose = self.docs.iter().filter_map(|doc| doc.path.clone()).chain(self.recent.iter().cloned());
                let mut seen = HashSet::new();
                let entries = loose
                    .filter(|path| seen.insert(path.clone()))
                    .map(|path| finder::Entry {
                        label: path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
                        detail: path.parent().map(|parent| parent.to_string_lossy().into_owned()).unwrap_or_default(),
                        target: finder::Target::File(path),
                    })
                    .collect();
                opened.fill(entries);
                Task::none()
            }
            (finder::Mode::Search, _) => {
                opened.busy = false;
                Task::none()
            }
            (finder::Mode::Tabs, _) => {
                let entries = self
                    .docs
                    .iter()
                    .map(|doc| finder::Entry {
                        label: format!("{}{}", if doc.dirty() { "• " } else { "" }, self.doc_name(doc)),
                        detail: doc.path.as_deref().and_then(Path::parent).map(tilde).unwrap_or_default(),
                        target: finder::Target::Tab(doc.id),
                    })
                    .collect();
                opened.fill(entries);
                if let Some(doc) = self.doc() {
                    opened.point_at(&finder::Target::Tab(doc.id));
                }
                Task::none()
            }
        };
        self.finder = Some(opened);
        self.dismiss_menu();
        Task::batch([operation::focus(FINDER_ID), task])
    }

    pub(super) fn close_finder(&mut self) {
        self.finder = None;
        self.finder_latest.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub(super) fn on_finder(&mut self, message: FinderMessage) -> Task<Message> {
        let Some(open) = &mut self.finder else { return Task::none() };
        match message {
            FinderMessage::Input(query) => {
                open.query = query;
                if open.mode != finder::Mode::Search {
                    open.rank();
                    return Task::none();
                }
                let generation = self.finder_latest.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                open.generation = generation;
                open.entries.clear();
                open.rank();
                let (Some(root), false) = (open.root.clone(), open.query.is_empty()) else {
                    open.busy = false;
                    return Task::none();
                };
                open.busy = true;
                let query = Query { text: open.query.clone(), ..Query::default() };
                let latest = Arc::clone(&self.finder_latest);
                let hidden = self.prefs.hidden_files;
                blocking(
                    move || finder::search(&root, &query, hidden, generation, &latest),
                    move |entries| Message::Finder(FinderMessage::Filled(generation, entries)),
                )
            }
            FinderMessage::Step(forward) => {
                open.step(forward);
                Task::none()
            }
            FinderMessage::Pick(index) => {
                open.selected = index;
                self.on_finder(FinderMessage::Submit)
            }
            FinderMessage::Filled(generation, entries) => {
                if open.generation == generation {
                    open.fill(entries);
                }
                Task::none()
            }
            FinderMessage::Close => {
                self.close_finder();
                operation::focus(EDITOR)
            }
            FinderMessage::Submit => {
                let Some(target) = open.current().map(|entry| entry.target.clone()) else { return Task::none() };
                self.close_finder();
                match target {
                    finder::Target::File(path) => self.open_path(path),
                    finder::Target::Tab(id) => {
                        if let Some(index) = self.index_of(id) {
                            self.select(index);
                        }
                        operation::focus(EDITOR)
                    }
                    finder::Target::Line(line) => {
                        self.place_line(line);
                        operation::focus(EDITOR)
                    }
                    finder::Target::Match(path, line) => {
                        if let Some(index) = self.index_of_path(&path) {
                            self.select(index);
                            self.place_line(line);
                            return operation::focus(EDITOR);
                        }
                        self.pending_jump = Some((path.clone(), line));
                        self.open_path(path)
                    }
                }
            }
        }
    }
}
