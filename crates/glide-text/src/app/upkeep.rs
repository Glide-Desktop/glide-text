use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use glide_app::menubar;
use glide_sdk::theme::motion;
use iced::futures::channel::mpsc::{UnboundedReceiver, unbounded};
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
const SYNC_HIGHLIGHT: usize = 8 * 1024;

type Watched = (u64, PathBuf, Option<SystemTime>);
pub(super) type Stamp = (u64, Option<SystemTime>, Option<SystemTime>);

pub(super) fn stamps(watched: Vec<Watched>) -> Vec<Stamp> {
    watched.into_iter().map(|(id, path, seen)| (id, seen, document::modified(&path))).collect()
}

pub(super) fn disk_changes(watched: Vec<Watched>) -> UnboundedReceiver<Vec<Stamp>> {
    let (sender, changes) = unbounded();
    let _ = std::thread::Builder::new().name("glide-text-disk".into()).spawn(move || {
        loop {
            std::thread::sleep(TICK);
            if sender.is_closed() {
                return;
            }
            let mut news = stamps(watched.clone());
            news.retain(|(_, seen, disk)| seen != disk);
            if !news.is_empty() && sender.unbounded_send(news).is_err() {
                return;
            }
        }
    });
    changes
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
            Subscription::run(config::changes).map(Message::Prefs),
        ];
        let watched = self.watched();
        if !watched.is_empty() {
            subscriptions
                .push(Subscription::run_with(watched, |watched| disk_changes(watched.clone())).map(Message::Stamped));
        }
        if self.notice.is_some() || self.doc().is_some_and(|doc| doc.detect_pending) {
            subscriptions.push(iced::time::every(TICK).map(|_| Message::Tick));
        }
        if self.session_key() != self.session_mark {
            subscriptions.push(iced::time::every(SESSION_EVERY).map(|_| Message::Tick));
        }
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
        let fits = |doc: &document::Document| doc.revision == revision || doc.lines.len() == lines.len();
        if let Some(index) = self.index_of(id).filter(|&index| fits(&self.docs[index])) {
            self.docs[index].install(revision, language, Arc::unwrap_or_clone(lines));
        }
    }

    fn session_key(&self) -> u64 {
        self.docs
            .iter()
            .map(|doc| doc.revision.wrapping_mul(31).wrapping_add(doc.id) + u64::from(doc.dirty()))
            .sum::<u64>()
            + self.docs.len() as u64
            + self.active as u64
    }

    pub(super) fn tick(&mut self) {
        self.notice.take_if(|(_, at)| at.elapsed() >= NOTICE);
        if let Some(doc) = self.doc_mut()
            && doc.detect_pending
        {
            if doc.text.len() <= DETECT_LIMIT {
                doc.redetect();
            } else {
                doc.detect_pending = false;
            }
        }
        if self.session_at.elapsed() >= SESSION_EVERY {
            self.session_at = Instant::now();
            let mark = self.session_key();
            if mark != self.session_mark {
                self.session_mark = mark;
                self.save_session();
            }
        }
    }

    pub(super) fn watched(&self) -> Vec<Watched> {
        let docs = self.docs.iter().filter(|doc| !doc.changed_on_disk);
        docs.filter_map(|doc| Some((doc.id, doc.path.clone()?, doc.disk))).collect()
    }

    pub(super) fn stamped(&mut self, stamps: Vec<Stamp>) -> Task<Message> {
        let mut tasks = Vec::new();
        for (id, seen, disk) in stamps {
            let Some(doc) = self.index_of(id).map(|index| &mut self.docs[index]) else { continue };
            if doc.disk != seen || disk == seen || doc.changed_on_disk {
                continue;
            }
            if let Some(path) = doc.path.clone().filter(|_| disk.is_some() && !doc.dirty()) {
                doc.disk = disk;
                tasks.push(blocking(move || document::read(&path), move |result| Message::Reloaded(id, result)));
            } else {
                doc.changed_on_disk = true;
                if disk.is_none() {
                    doc.saved = u64::MAX;
                }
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
        let shown = self.table.as_ref().map(|table| table.doc).or(self.markdown.as_ref().map(|(id, ..)| *id));
        if shown == Some(doc.id) && !doc.resting() {
            return;
        }
        let key = (doc.id, doc.revision);
        if let Some(delimiter) = doc.table_delimiter() {
            self.markdown = None;
            if self.table.as_ref().is_none_or(|table| (table.doc, table.revision) != key) {
                let rows = crate::table::parse(&doc.text, delimiter);
                let widths = crate::table::widths(&rows);
                self.table = Some(crate::table::Table { doc: key.0, revision: key.1, rows, widths });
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
