use std::ffi::OsString;
use std::path::{Path, PathBuf};

use glide_sdk::chooser;
use iced::Task;

use super::{App, Message};
use crate::config::{self, Session, SessionTab};
use crate::document::{self, Decoded, Document};
use crate::syntax::Language;

fn write_session(order: u64, drafts: Option<&Path>, writes: &[(PathBuf, String)], session: &Session) -> bool {
    static WRITTEN: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
    let mut written = WRITTEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if order < *written {
        return true;
    }
    *written = order;
    let mut kept = true;
    if let Some(folder) = drafts {
        if !writes.is_empty() && std::fs::create_dir_all(folder).is_ok() {
            let _ = std::fs::set_permissions(
                folder,
                <std::fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700),
            );
        }
        for (file, text) in writes {
            if let Err(error) = glide_config::write_private(file, text.as_bytes()) {
                eprintln!("glide-text: a draft was not saved: {error}");
                kept = false;
            }
        }
    }
    if let Err(error) = config::save_session(session) {
        eprintln!("glide-text: the session was not saved: {error}");
        return false;
    }
    if let Some(folder) = drafts
        && let Ok(entries) = std::fs::read_dir(folder)
    {
        for entry in entries.flatten() {
            if !writes.iter().any(|(file, _)| *file == entry.path()) {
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

impl App {
    pub(super) fn restore(&mut self, session: &Session) -> Task<Message> {
        let mut tasks = Vec::new();
        if let Some(folder) = session.folder.clone().filter(|folder| folder.is_dir()) {
            tasks.push(self.open_folder(folder));
        }
        for tab in &session.tabs {
            let draft = tab.draft.as_deref().and_then(|draft| std::fs::read_to_string(draft).ok());
            let decoded = match (&draft, &tab.path) {
                (Some(text), _) => Some(Decoded::plain(text.clone())),
                (None, Some(path)) => document::read(path).ok(),
                (None, None) => None,
            };
            let Some(decoded) = decoded else { continue };
            let id = self.take_id();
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
            doc.pinned = tab.language.as_deref().and_then(Language::from_key);
            let at =
                document::offset(&doc.text, iced::widget::text_editor::Position { line: tab.line, column: tab.column });
            doc.place(at..at);
            self.docs.push(doc);
        }
        self.active = session.active.min(self.docs.len().saturating_sub(1));
        Task::batch(tasks)
    }

    pub(super) fn save_session(&mut self) -> Option<std::thread::JoinHandle<bool>> {
        static ORDER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        self.primary.as_ref()?;
        let keep = self.prefs.restore_session;
        let drafts = config::drafts();
        let mut tabs = Vec::new();
        let mut writes: Vec<(PathBuf, String)> = Vec::new();
        let mut unkept = false;
        for doc in &mut self.docs {
            if !keep {
                break;
            }
            let dirty = doc.dirty() && !(doc.path.is_none() && doc.text.is_empty());
            if doc.path.is_none() && doc.text.is_empty() {
                continue;
            }
            if !dirty && doc.path.as_deref().is_some_and(|path| path.to_str().is_none()) {
                continue;
            }
            let draft = if dirty {
                drafts.as_ref().map(|folder| {
                    let file = doc
                        .draft
                        .clone()
                        .unwrap_or_else(|| folder.join(format!("{}-{}.txt", std::process::id(), doc.id)));
                    doc.draft = Some(file.clone());
                    writes.push((file.clone(), doc.text.clone()));
                    file
                })
            } else {
                None
            };
            unkept |= dirty && draft.is_none();
            let cursor = doc.cursor().position;
            let disk = doc
                .disk
                .filter(|_| draft.is_some())
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .and_then(|since| u64::try_from(since.as_nanos()).ok());
            tabs.push(SessionTab {
                path: doc.path.clone(),
                draft,
                language: doc.pinned.map(|language| language.key().to_string()),
                disk,
                line: cursor.line,
                column: cursor.column,
            });
        }
        let session = Session {
            folder: self.tree.as_ref().map(|tree| tree.root.clone()).filter(|root| keep && root.to_str().is_some()),
            active: self.active.min(tabs.len().saturating_sub(1)),
            tabs,
            recent: self.recent.iter().filter(|path| path.to_str().is_some()).cloned().collect(),
        };
        let order = ORDER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        std::thread::Builder::new()
            .name("glide-text-session".into())
            .spawn(move || write_session(order, drafts.as_deref(), &writes, &session) && !unkept)
            .ok()
    }
}
