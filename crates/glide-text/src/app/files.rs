use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use glide_sdk::chooser::{self, Ask, Chosen, Purpose};
use iced::Task;
use iced::widget::operation;

use super::system::{blocking, open_detached};
use super::{App, DialogKind, EDITOR, Message};
use crate::config;
use crate::document::{self, Decoded, Document, LoadError};
use crate::edit;
use crate::history::Kind;
use crate::i18n::Key as Text;
use crate::tree::{self, Entry, Tree};

pub(super) const DETECT_LIMIT: usize = 1024 * 1024;

#[must_use]
pub(crate) fn suggested_name(document: &Document, untitled: &str) -> String {
    if let Some(name) = document.path.as_deref().and_then(Path::file_name) {
        return name.to_string_lossy().into_owned();
    }
    let first = document.text.lines().find(|line| !line.trim().is_empty()).unwrap_or_default();
    let first = first.trim().trim_start_matches(['#', '/', '*', '-', ' ']).trim();
    let stem: String = first
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') && !c.is_control())
        .take(40)
        .collect();
    let stem = stem.trim();
    let stem = if stem.is_empty() { untitled } else { stem };
    format!("{stem}.{}", document.language().extension())
}

impl App {
    pub(super) fn reloaded(&mut self, id: u64, result: Result<Decoded, LoadError>) {
        let reverting = self.reverting.remove(&id);
        if let Some(index) = self.index_of(id) {
            match result {
                Ok(decoded) if reverting || !self.docs[index].dirty() => self.docs[index].reload(&decoded),
                _ => self.docs[index].changed_on_disk = true,
            }
        }
    }

    pub(super) fn save_to(&mut self, id: u64, chosen: Chosen) -> Task<Message> {
        match chosen {
            Chosen::Paths(paths) => match paths.into_iter().next() {
                Some(path) => self.write(id, path),
                None => self.abort_queue(),
            },
            Chosen::Cancelled => self.abort_queue(),
            Chosen::Failed(error) => {
                self.tell(format!("{}: {error}", Text::ChooserFailed.text(self.lang)));
                self.abort_queue()
            }
        }
    }

    pub(super) fn listed(
        &mut self, folder: &Path, generation: u64, result: Result<Vec<Entry>, String>,
    ) -> Task<Message> {
        if let Some(tree) = &mut self.tree
            && tree.arrived(folder, generation)
        {
            tree.fill(folder, result.unwrap_or_default());
            return Task::batch(tree.pending().into_iter().map(|path| self.list(path)));
        }
        Task::none()
    }

    pub(super) fn click_tree(&mut self, path: PathBuf) -> Task<Message> {
        if path.is_dir() {
            let wanted = self.tree.as_mut().and_then(|tree| tree.toggle(&path));
            return wanted.map_or_else(Task::none, |folder| self.list(folder));
        }
        self.open_path(path)
    }

    pub(super) fn answer_disk_change(&mut self, reload: bool) -> Task<Message> {
        let Some(doc) = self.doc_mut() else { return Task::none() };
        doc.changed_on_disk = false;
        if reload && doc.path.is_some() {
            let id = doc.id;
            self.revert(id)
        } else {
            doc.disk = doc.path.as_deref().and_then(document::modified);
            if doc.disk.is_none() {
                doc.saved = u64::MAX;
            }
            Task::none()
        }
    }

    pub(super) fn follow_link(&mut self, uri: &str) -> Task<Message> {
        if uri.starts_with("http://") || uri.starts_with("https://") || uri.starts_with("mailto:") {
            open_detached("xdg-open", &[uri]);
        } else if let Some(base) = self.doc().and_then(|doc| doc.path.as_deref()?.parent().map(Path::to_path_buf)) {
            let link = glide_config::uri::decode(uri.split('#').next().unwrap_or_default());
            let target = base.join(<OsString as std::os::unix::ffi::OsStringExt>::from_vec(link));
            if target.is_file() {
                return self.open_path(target);
            }
        }
        Task::none()
    }

    fn nearby_folder(&self, doc: Option<&Document>) -> Option<PathBuf> {
        doc.and_then(|doc| doc.path.as_deref()?.parent().map(Path::to_path_buf))
            .or_else(|| self.tree.as_ref().map(|tree| tree.root.clone()))
            .or_else(glide_config::home)
    }

    pub(super) fn choose(&mut self, purpose: Purpose) -> Task<Message> {
        let lang = self.lang;
        let folder = self.nearby_folder(self.doc());
        let (title, accept) = match purpose {
            Purpose::Open => (Text::Open, Text::OpenItem),
            Purpose::Folder => (Text::OpenFolder, Text::OpenItem),
            Purpose::Save => (Text::SaveAs, Text::Save),
        };
        let ask = Ask {
            purpose,
            title: title.text(lang).trim_end_matches('…').to_string(),
            accept: accept.text(lang).to_string(),
            name: None,
            folder,
        };
        Task::perform(chooser::spawn(ask), move |chosen| Message::Chosen(purpose, chosen.unwrap_or(Chosen::Cancelled)))
    }

    pub(super) fn chosen(&mut self, purpose: Purpose, chosen: Chosen) -> Task<Message> {
        match chosen {
            Chosen::Paths(paths) => match purpose {
                Purpose::Folder => paths.into_iter().next().map_or_else(Task::none, |folder| self.open_folder(folder)),
                _ => Task::batch(paths.into_iter().map(|path| self.open_path(path)).collect::<Vec<_>>()),
            },
            Chosen::Cancelled => Task::none(),
            Chosen::Failed(error) => {
                self.tell(format!("{}: {error}", Text::ChooserFailed.text(self.lang)));
                Task::none()
            }
        }
    }

    pub fn open_path(&mut self, path: PathBuf) -> Task<Message> {
        if path.is_dir() {
            return self.open_folder(path);
        }
        if let Some(index) = self.index_of_path(&path) {
            self.select(index);
            return operation::focus(EDITOR);
        }
        let read = path.clone();
        blocking(move || document::read(&read), move |result| Message::Loaded(path, result))
    }

    pub(super) fn loaded(&mut self, path: PathBuf, result: Result<Decoded, LoadError>) -> Task<Message> {
        let jump = self.pending_jump.take_if(|(jump, _)| *jump == path).map(|(_, line)| line);
        let decoded = match result {
            Ok(decoded) => decoded,
            Err(LoadError::Io(_)) if !path.exists() => Decoded::plain(String::new()),
            Err(error) => {
                let reason = match error {
                    LoadError::Binary => Text::Binary.text(self.lang).to_string(),
                    LoadError::Corrupt => Text::Corrupt.text(self.lang).to_string(),
                    LoadError::Large(size) => {
                        format!("{} ({} MB)", Text::TooLarge.text(self.lang), size / (1024 * 1024))
                    }
                    LoadError::Io(error) => error,
                };
                self.tell(format!("{} {}: {reason}", Text::OpenFailed.text(self.lang), path.display()));
                return Task::none();
            }
        };
        if let Some(index) = self.index_of_path(&path) {
            self.select(index);
            if let Some(line) = jump {
                self.place_line(line);
            }
            return operation::focus(EDITOR);
        }
        self.restoring.retain(|(_, tab)| tab.path.as_deref() != Some(&path));
        config::remember(&mut self.recent, &path);
        let reveal = self.tree.as_mut().map(|tree| tree.reveal(&path)).unwrap_or_default();
        let id = self.take_id();
        let mixed = decoded.mixed;
        let doc = Document::open(id, path, decoded);
        if mixed {
            self.tell(Text::MixedEndings.text(self.lang).to_string());
        }
        let replace =
            self.doc().is_some_and(|current| current.path.is_none() && current.text.is_empty() && !current.dirty());
        if replace {
            self.docs[self.active] = doc;
        } else {
            let at = if self.docs.is_empty() { 0 } else { self.active + 1 };
            self.docs.insert(at, doc);
            self.active = at;
        }
        if let Some(line) = jump {
            self.place_line(line);
        }
        let mut tasks: Vec<_> = reveal.into_iter().map(|folder| self.list(folder)).collect();
        tasks.push(operation::focus(EDITOR));
        Task::batch(tasks)
    }

    pub fn open_folder(&mut self, folder: PathBuf) -> Task<Message> {
        config::remember(&mut self.recent, &folder);
        self.tree = Some(Tree::new(folder.clone()));
        if !self.prefs.sidebar {
            self.prefs.sidebar = true;
            self.store_prefs();
        }
        self.list(folder)
    }

    fn list(&mut self, folder: PathBuf) -> Task<Message> {
        let Some(generation) = self.tree.as_mut().and_then(|tree| tree.ask(&folder)) else { return Task::none() };
        let hidden = self.prefs.hidden_files;
        let read = folder.clone();
        blocking(
            move || tree::list(&read, hidden).map_err(|error| error.to_string()),
            move |result| Message::Listed(folder, generation, result),
        )
    }

    pub(super) fn refresh_tree(&mut self) -> Task<Message> {
        let Some(tree) = &mut self.tree else { return Task::none() };
        tree.generation += 1;
        let root = tree.root.clone();
        self.list(root)
    }

    pub(super) fn save_active(&mut self, as_new: bool) -> Task<Message> {
        let Some(id) = self.doc().map(|doc| doc.id) else { return Task::none() };
        self.queue.clear();
        self.after = None;
        self.save(id, as_new)
    }

    pub(super) fn save(&mut self, id: u64, as_new: bool) -> Task<Message> {
        let Some(index) = self.index_of(id) else { return self.abort_queue() };
        let doc = &self.docs[index];
        if let (Some(path), false) = (doc.path.clone(), as_new) {
            let disk = document::modified(&path);
            // The poll may be a second behind, so the file itself is asked too. A deleted one has nothing to lose.
            if disk.is_some() && (doc.changed_on_disk || disk != doc.disk) {
                return self.show(DialogKind::Overwrite { id, path });
            }
            return self.write(id, path);
        }
        let ask = Ask {
            purpose: Purpose::Save,
            title: Text::SaveAs.text(self.lang).trim_end_matches('…').to_string(),
            accept: Text::Save.text(self.lang).to_string(),
            name: Some(suggested_name(doc, self.untitled())),
            folder: self.nearby_folder(Some(doc)),
        };
        Task::perform(chooser::spawn(ask), move |chosen| Message::SaveTo(id, chosen.unwrap_or(Chosen::Cancelled)))
    }

    pub(super) fn write(&mut self, id: u64, path: PathBuf) -> Task<Message> {
        let trim = self.prefs.trim_on_save;
        let Some(index) = self.index_of(id) else { return Task::none() };
        if let Some(hazard) = self.docs[index].hazard() {
            return self.show(DialogKind::Encoding { id, path, hazard });
        }
        let doc = &mut self.docs[index];
        if trim && let Some(text) = edit::trim_trailing(&doc.text) {
            let caret = document::offset(&text, document::position(&doc.text, doc.selected().start));
            let whole = 0..doc.text.len();
            doc.replace(whole, &text, Kind::Other);
            doc.place(caret..caret);
        }
        let generation = doc.save_point();
        let bytes = doc.bytes();
        let target = path.clone();
        blocking(
            move || document::write(&target, &bytes).map_err(|error| error.to_string()),
            move |result| Message::Saved(id, path, generation, result),
        )
    }

    pub(super) fn saved(
        &mut self, id: u64, path: &Path, generation: u64, result: Result<SystemTime, String>,
    ) -> Task<Message> {
        match result {
            Ok(disk) => {
                if let Some(index) = self.index_of(id) {
                    let doc = &mut self.docs[index];
                    doc.mark_saved(path.to_path_buf(), disk);
                    doc.saved = generation;
                    if !doc.dirty()
                        && let Some(draft) = doc.draft.take()
                    {
                        let _ = std::fs::remove_file(draft);
                    }
                }
                config::remember(&mut self.recent, path);
                let tree = self.tree.as_ref().is_some_and(|tree| path.starts_with(&tree.root));
                let refresh = if tree { self.refresh_tree() } else { Task::none() };
                Task::batch([refresh, self.next_in_queue()])
            }
            Err(error) => {
                self.tell(format!("{} {}: {error}", Text::SaveFailed.text(self.lang), path.display()));
                self.abort_queue()
            }
        }
    }

    pub(super) fn next_in_queue(&mut self) -> Task<Message> {
        if self.queue.is_empty() {
            return match self.after.take() {
                Some(after) => self.finish(after),
                None => Task::none(),
            };
        }
        let id = self.queue.remove(0);
        self.save(id, false)
    }

    pub(super) fn abort_queue(&mut self) -> Task<Message> {
        self.queue.clear();
        self.after = None;
        self.batch.clear();
        Task::none()
    }

    pub(super) fn revert(&mut self, id: u64) -> Task<Message> {
        let Some(path) = self.index_of(id).and_then(|index| self.docs[index].path.clone()) else {
            return Task::none();
        };
        self.reverting.insert(id);
        blocking(move || document::read(&path), move |result| Message::Reloaded(id, result))
    }
}
