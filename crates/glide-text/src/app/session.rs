use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use glide_sdk::chooser;
use iced::Task;

use super::system::blocking;
use super::{App, Message};
use crate::config::{self, Session, SessionTab};
use crate::document::{self, Decoded, Document, LoadError};
use crate::syntax::Language;

pub(super) struct Draft {
    file: PathBuf,
    text: String,
    revision: u64,
    written: Arc<AtomicU64>,
}

pub(super) fn draft(doc: &mut Document, folder: &Path) -> (PathBuf, Option<Draft>) {
    let name = || folder.join(format!("{}-{}.txt", std::process::id(), doc.id));
    let file = doc.draft.clone().unwrap_or_else(name);
    doc.draft = Some(file.clone());
    let kept = doc.drafted.load(Ordering::Acquire) == doc.revision && file.exists();
    let draft = (!kept).then(|| Draft {
        file: file.clone(),
        text: doc.text.clone(),
        revision: doc.revision,
        written: Arc::clone(&doc.drafted),
    });
    (file, draft)
}

pub(super) fn write_drafts(folder: &Path, writes: &[Draft]) -> bool {
    if !writes.is_empty() && std::fs::create_dir_all(folder).is_ok() {
        let _ = std::fs::set_permissions(
            folder,
            <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700),
        );
    }
    let mut kept = true;
    for draft in writes {
        match glide_config::write_private(&draft.file, draft.text.as_bytes()) {
            Ok(()) => draft.written.store(draft.revision, Ordering::Release),
            Err(error) => {
                eprintln!("glide-text: a draft was not saved: {error}");
                kept = false;
            }
        }
    }
    kept
}

fn write_session(order: u64, drafts: Option<&Path>, writes: &[Draft], session: &Session) -> bool {
    static WRITTEN: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
    let mut written = WRITTEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if order < *written {
        return true;
    }
    *written = order;
    let kept = drafts.is_none_or(|folder| write_drafts(folder, writes));
    if let Err(error) = config::save_session(session) {
        eprintln!("glide-text: the session was not saved: {error}");
        return false;
    }
    if let Some(folder) = drafts
        && let Ok(entries) = std::fs::read_dir(folder)
    {
        for entry in entries.flatten() {
            if !session.tabs.iter().any(|tab| tab.draft.as_ref() == Some(&entry.path())) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    kept
}

pub(super) fn claim_primary() -> Option<std::fs::File> {
    let folder = config::state_dir()?;
    std::fs::create_dir_all(&folder).ok()?;
    let file =
        std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(folder.join("instance.lock")).ok()?;
    file.try_lock().ok()?;
    Some(file)
}

#[must_use]
pub fn parse_args<I: IntoIterator<Item = OsString>>(args: I) -> (bool, Vec<PathBuf>) {
    let mut fresh = false;
    let mut paths = Vec::new();
    for arg in args {
        fresh |= arg == "--new-window";
        if arg.as_encoded_bytes().starts_with(b"--") {
            continue;
        }
        paths.push(arg.to_str().and_then(chooser::uri_path).unwrap_or_else(|| PathBuf::from(arg)));
    }
    (fresh, paths)
}

fn resume(doc: &mut Document, tab: &SessionTab) {
    doc.pinned = tab.language.as_deref().and_then(Language::from_key);
    let at = document::offset(&doc.text, iced::widget::text_editor::Position { line: tab.line, column: tab.column });
    doc.place(at..at);
}

fn after_older(ids: impl Iterator<Item = u64>, id: u64) -> usize {
    ids.enumerate().filter(|(_, known)| *known < id).last().map_or(0, |(at, _)| at + 1)
}

impl App {
    pub(super) fn restore(&mut self, session: &Session, opened: &[PathBuf]) -> Task<Message> {
        let mut tasks = Vec::new();
        if let Some(folder) = session.folder.clone().filter(|folder| folder.is_dir()) {
            tasks.push(self.open_folder(folder));
        }
        let mut active = None;
        for (index, tab) in session.tabs.iter().enumerate() {
            let id = self.take_id();
            if index != session.active
                && tab.draft.is_none()
                && let Some(path) = tab.path.clone().filter(|path| !opened.contains(path))
            {
                self.restoring.push((id, tab.clone()));
                tasks.push(blocking(move || document::read(&path), move |result| Message::Restored(id, result)));
                continue;
            }
            let draft = tab.draft.as_deref().and_then(|draft| std::fs::read_to_string(draft).ok());
            let decoded = match (&draft, &tab.path) {
                (Some(text), _) => Some(Decoded::plain(text.clone())),
                (None, Some(path)) => document::read(path).ok(),
                (None, None) => None,
            };
            let Some(decoded) = decoded else { continue };
            let mut doc = if let Some(path) = &tab.path {
                Document::open(id, path.clone(), decoded)
            } else {
                let mut doc = Document::new(id, self.next_untitled());
                doc.set_text(decoded.text);
                doc.detected = crate::detect::detect(None, &doc.text);
                doc
            };
            if let Some(path) = tab.path.as_deref().filter(|_| draft.is_some())
                && let Ok(disk) = document::read(path)
            {
                doc.encoding = disk.encoding;
                doc.bom = disk.bom;
                doc.ending = disk.ending;
                doc.trust = document::Trust::of(disk.suspect);
            }
            if draft.is_some() {
                doc.saved = u64::MAX;
                doc.draft.clone_from(&tab.draft);
                if tab.path.is_some()
                    && let Some(stamp) = tab.disk
                {
                    doc.disk = Some(std::time::UNIX_EPOCH + std::time::Duration::from_nanos(stamp));
                }
            }
            resume(&mut doc, tab);
            if index == session.active {
                active = Some(self.docs.len());
            }
            self.docs.push(doc);
        }
        self.active = active.unwrap_or_else(|| session.active.min(self.docs.len().saturating_sub(1)));
        Task::batch(tasks)
    }

    pub(super) fn restored(&mut self, id: u64, result: Result<Decoded, LoadError>) {
        let Some(at) = self.restoring.iter().position(|(waiting, _)| *waiting == id) else { return };
        let (_, tab) = self.restoring.remove(at);
        if let (Ok(decoded), Some(path)) = (result, tab.path.clone())
            && self.index_of_path(&path).is_none()
        {
            let mut doc = Document::open(id, path, decoded);
            resume(&mut doc, &tab);
            let at = after_older(self.docs.iter().map(|doc| doc.id), id);
            self.docs.insert(at, doc);
            if at <= self.active && self.docs.len() > 1 {
                self.active += 1;
            }
        }
        if self.docs.is_empty() && self.restoring.is_empty() {
            self.new_document();
        }
    }

    pub(super) fn save_session(&mut self) -> Option<std::thread::JoinHandle<bool>> {
        static ORDER: AtomicU64 = AtomicU64::new(0);
        self.primary.as_ref()?;
        let keep = self.prefs.restore_session;
        let drafts = config::drafts();
        let mut tabs = Vec::new();
        let mut writes = Vec::new();
        let mut unkept = false;
        for doc in &mut self.docs {
            let dirty = keep && doc.dirty() && !(doc.path.is_none() && doc.text.is_empty());
            if !dirty {
                doc.drafted = Arc::new(AtomicU64::new(u64::MAX));
            }
            if !keep {
                continue;
            }
            if doc.path.is_none() && doc.text.is_empty() {
                continue;
            }
            if !dirty && doc.path.as_deref().is_some_and(|path| path.to_str().is_none()) {
                continue;
            }
            let draft = drafts.as_ref().filter(|_| dirty).map(|folder| {
                let (file, unwritten) = draft(doc, folder);
                writes.extend(unwritten);
                file
            });
            unkept |= dirty && draft.is_none();
            let cursor = doc.cursor().position;
            let disk = doc
                .disk
                .filter(|_| draft.is_some())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|since| u64::try_from(since.as_nanos()).ok());
            tabs.push((
                doc.id,
                SessionTab {
                    path: doc.path.clone(),
                    draft,
                    language: doc.pinned.map(|language| language.key().to_string()),
                    disk,
                    line: cursor.line,
                    column: cursor.column,
                },
            ));
        }
        for (id, tab) in self.restoring.iter().filter(|_| keep) {
            tabs.insert(after_older(tabs.iter().map(|(id, _)| *id), *id), (*id, tab.clone()));
        }
        let shown = self.doc().and_then(|doc| tabs.iter().position(|(id, _)| *id == doc.id));
        let session = Session {
            folder: self.tree.as_ref().map(|tree| tree.root.clone()).filter(|root| keep && root.to_str().is_some()),
            active: shown.unwrap_or_else(|| self.active.min(tabs.len().saturating_sub(1))),
            tabs: tabs.into_iter().map(|(_, tab)| tab).collect(),
            recent: self.recent.iter().filter(|path| path.to_str().is_some()).cloned().collect(),
        };
        let order = ORDER.fetch_add(1, Ordering::Relaxed) + 1;
        std::thread::Builder::new()
            .name("glide-text-session".into())
            .spawn(move || write_session(order, drafts.as_deref(), &writes, &session) && !unkept)
            .ok()
    }
}
