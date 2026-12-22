use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use glide_app::menubar;
use glide_sdk::theme::motion;
use iced::widget::markdown;
use iced::{Subscription, Task, window};

use super::files::DETECT_LIMIT;
use super::system::blocking;
use super::{App, Message};
use crate::config;
use crate::document;
use crate::syntax::{self, Language, Lines};

const TICK: Duration = Duration::from_secs(1);
const NOTICE: Duration = Duration::from_secs(4);
const SESSION_EVERY: Duration = Duration::from_secs(10);
const SYNC_HIGHLIGHT: usize = 96 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Poll {
    Idle,
    Asked,
}

type Watched = (u64, PathBuf, Option<SystemTime>);
pub(super) type Stamp = (u64, Option<SystemTime>, Option<SystemTime>);

pub(super) fn stamps(watched: Vec<Watched>) -> Vec<Stamp> {
    watched.into_iter().map(|(id, path, seen)| (id, seen, document::modified(&path))).collect()
}

impl App {
    fn animating(&self) -> bool {
        self.notice.as_ref().is_some_and(|(_, at)| at.elapsed() < motion::t2())
            || self.menu.as_ref().is_some_and(|menu| menu.reveal.is_animating(motion::t2()))
            || self.status_reveal.is_animating(motion::t2())
            || self.finder.as_ref().is_some_and(|finder| finder.reveal.is_animating(motion::t2()))
            || self.dialog.as_ref().is_some_and(|dialog| dialog.reveal.is_animating(motion::t2()))
            || self.closing.as_ref().is_some_and(|dialog| dialog.reveal.is_animating(motion::t2()))
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subscriptions = vec![
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
                _ => None,
            }),
            iced::time::every(TICK).map(|_| Message::Tick),
            Subscription::run(config::changes).map(Message::Prefs),
        ];
        if let Some(handles) = self.handles {
            subscriptions.push(Subscription::run_with(handles, menubar::events).map(Message::MenuBar));
        }
        if self.animating() {
            subscriptions.push(window::frames().map(|_| Message::Frame));
        }
        Subscription::batch(subscriptions)
    }

    pub(super) fn highlighted(&mut self, id: u64, revision: u64, language: Language, lines: Arc<Lines>) {
        self.in_flight.remove(&id);
        if let Some(index) = self.index_of(id) {
            self.docs[index].install(revision, language, Arc::unwrap_or_clone(lines));
        }
    }

    pub(super) fn tick(&mut self) -> Task<Message> {
        self.notice.take_if(|(_, at)| at.elapsed() >= NOTICE);
        if let Some(doc) = self.doc_mut()
            && doc.detect_pending
            && doc.text.len() <= DETECT_LIMIT
        {
            doc.redetect();
        }
        let mut tasks = Vec::new();
        let watched = self.watched();
        if self.disk == Poll::Idle && !watched.is_empty() {
            self.disk = Poll::Asked;
            tasks.push(blocking(move || stamps(watched), Message::Stamped));
        }
        if self.session_at.elapsed() >= SESSION_EVERY {
            self.session_at = Instant::now();
            let mark: u64 = self.docs.iter().map(|doc| doc.revision.wrapping_mul(31).wrapping_add(doc.id)).sum::<u64>()
                + self.docs.len() as u64
                + self.active as u64;
            if mark != self.session_mark {
                self.session_mark = mark;
                self.save_session();
            }
        }
        Task::batch(tasks)
    }

    pub(super) fn watched(&self) -> Vec<Watched> {
        let docs = self.docs.iter().filter(|doc| !doc.changed_on_disk);
        docs.filter_map(|doc| Some((doc.id, doc.path.clone()?, doc.disk))).collect()
    }

    pub(super) fn stamped(&mut self, stamps: Vec<Stamp>) -> Task<Message> {
        self.disk = Poll::Idle;
        let mut tasks = Vec::new();
        for (id, seen, disk) in stamps {
            let Some(doc) = self.index_of(id).map(|index| &mut self.docs[index]) else { continue };
            if doc.disk != seen || disk == seen || doc.changed_on_disk {
                continue;
            }
            match doc.path.clone().filter(|_| disk.is_some() && !doc.dirty()) {
                Some(path) => {
                    doc.disk = disk;
                    tasks.push(blocking(move || document::read(&path), move |result| Message::Reloaded(id, result)));
                }
                None => doc.changed_on_disk = true,
            }
        }
        Task::batch(tasks)
    }

    pub(super) fn schedule(&mut self) -> Task<Message> {
        let Some(doc) = self.docs.get_mut(self.active) else { return Task::none() };
        if !doc.stale() || self.in_flight.contains(&doc.id) {
            return Task::none();
        }
        let language = doc.language();
        let revision = doc.revision;
        if language == Language::Plain {
            let count = doc.text.matches('\n').count() + 1;
            doc.install(revision, language, vec![Vec::new(); count]);
            return Task::none();
        }
        if doc.text.len() <= SYNC_HIGHLIGHT {
            let lines = syntax::highlight(language, &doc.text);
            doc.install(revision, language, lines);
            return Task::none();
        }
        let id = doc.id;
        let text = doc.text.clone();
        self.in_flight.insert(id);
        blocking(
            move || Arc::new(syntax::highlight(language, &text)),
            move |lines| Message::Highlighted(id, revision, language, lines),
        )
    }

    pub(super) fn refresh_preview(&mut self) {
        if !self.previewing() {
            self.markdown = None;
            self.table = None;
            return;
        }
        let Some(doc) = self.docs.get(self.active) else { return };
        let key = (doc.id, doc.revision);
        if let Some(delimiter) = doc.table_delimiter() {
            self.markdown = None;
            if self.table.as_ref().is_none_or(|(id, revision, _)| (*id, *revision) != key) {
                self.table = Some((key.0, key.1, crate::table::parse(&doc.text, delimiter)));
            }
            return;
        }
        self.table = None;
        if self.markdown.as_ref().is_some_and(|(id, revision, _)| (*id, *revision) == key) {
            return;
        }
        let items = markdown::parse(&doc.text).collect();
        self.markdown = Some((key.0, key.1, items));
    }
}
