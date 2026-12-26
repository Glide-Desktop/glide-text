use glide_sdk::chooser::Purpose;
use glide_sdk::window::Action as WindowAction;
use iced::widget::{operation, text_editor::Action};
use iced::{Task, clipboard};

use super::files::DETECT_LIMIT;
use super::system::{open_detached, show_in_files};
use super::{App, Bar, Command, DialogKind, EDITOR, GOTO_ID, MenuKind, Message};
use crate::config;
use crate::document::{self, Document, Ending};
use crate::edit;
use crate::finder;
use crate::history::Kind;
use crate::i18n::Key as Text;
use crate::syntax::Language;

fn pair_change(doc: &Document, action: &Action) -> Option<edit::Change> {
    use iced::widget::text_editor::Edit;
    let Action::Edit(edit) = action else { return None };
    match edit {
        Edit::Insert(c) => edit::typed(&doc.text, &doc.selected(), *c, doc.language()),
        Edit::Backspace => edit::backspace_pair(&doc.text, &doc.selected(), doc.language()),
        _ => None,
    }
}

fn date_time() -> String {
    glide_config::local_time().map_or_else(String::new, |time| {
        format!("{:04}-{:02}-{:02} {:02}:{:02}", time.year, time.month, time.day, time.hour, time.minute)
    })
}

impl App {
    pub(super) fn edit_text(&mut self, action: Action) {
        let pasted = matches!(action, Action::Edit(iced::widget::text_editor::Edit::Paste(_)));
        if self.prefs.auto_pair
            && let Some(doc) = self.doc_mut()
            && let Some(change) = pair_change(doc, &action)
        {
            doc.replace(change.range, &change.text, Kind::Other);
            doc.place(change.select);
            return;
        }
        if let Some(doc) = self.doc_mut()
            && doc.perform(action)
        {
            if pasted && doc.text.len() <= DETECT_LIMIT {
                doc.redetect();
            }
            self.dismiss_menu();
        }
    }

    pub(super) fn pasted(&mut self, text: Option<String>) {
        if let (Some(text), Some(doc)) = (text, self.doc_mut()) {
            let range = doc.selected();
            doc.replace(range, &text, Kind::Other);
            if doc.text.len() <= DETECT_LIMIT {
                doc.redetect();
            }
        }
    }

    #[allow(clippy::too_many_lines)] // The command dispatcher: one short arm per menu or shortcut command
    pub(super) fn command(&mut self, command: Command) -> Task<Message> {
        let keeps_menu = matches!(command, Command::Recent | Command::Syntax | Command::TabWidths | Command::Endings);
        let target = self.menu_tab().or_else(|| self.doc().map(|doc| doc.id));
        if !keeps_menu {
            self.dismiss_menu();
        }
        match command {
            Command::New => {
                self.new_document();
                return operation::focus(EDITOR);
            }
            Command::NewWindow => {
                if let Ok(exe) = std::env::current_exe() {
                    open_detached(&exe.to_string_lossy(), &["--new-window"]);
                }
            }
            Command::Open => return self.choose(Purpose::Open),
            Command::OpenFolder => return self.choose(Purpose::Folder),
            Command::Recent => self.open_nested(MenuKind::Recent),
            Command::OpenRecent(index) => return self.open_recent(index),
            Command::ClearRecent => {
                self.recent.clear();
                self.save_session();
            }
            Command::Save => return self.save_active(false),
            Command::SaveAs => return self.save_active(true),
            Command::SaveAll => {
                self.queue = self.docs.iter().filter(|doc| doc.dirty()).map(|doc| doc.id).collect();
                self.after = None;
                return self.next_in_queue();
            }
            Command::Revert => {
                let Some(doc) = self.doc() else { return Task::none() };
                let (true, id) = (doc.path.is_some(), doc.id) else { return Task::none() };
                return self.show(DialogKind::Revert(id));
            }
            Command::ShowInFiles => {
                if let Some(path) = self.path_of(target) {
                    show_in_files(path);
                }
            }
            Command::CopyPath => {
                return self
                    .path_of(target)
                    .map_or_else(Task::none, |path| clipboard::write(path.display().to_string()));
            }
            Command::Close => return target.map_or_else(Task::none, |id| self.close_many(vec![id])),
            Command::CloseTab(index) => {
                return self.docs.get(index).map(|doc| doc.id).map_or_else(Task::none, |id| self.close_many(vec![id]));
            }
            Command::CloseOthers | Command::CloseRight | Command::CloseSaved | Command::CloseAll => {
                return self.close_group(command, target);
            }
            Command::ReopenClosed => return self.reopen_closed(),
            Command::Tabs => return self.open_finder(finder::Mode::Tabs),
            Command::CloseFolder => self.tree = None,
            Command::CloseWindow => return self.request_window_close(),
            Command::Undo | Command::Redo => {
                if let Some(doc) = self.doc_mut() {
                    if command == Command::Undo {
                        doc.undo()
                    } else {
                        doc.redo()
                    };
                }
            }
            Command::Cut | Command::Copy => return self.cut_or_copy(command),
            Command::Paste => return Task::batch([clipboard::read().map(Message::Pasted), operation::focus(EDITOR)]),
            Command::SelectAll => {
                if let Some(doc) = self.doc_mut() {
                    doc.perform(Action::SelectAll);
                }
                return operation::focus(EDITOR);
            }
            Command::Newline => self.newline(),
            Command::DuplicateLine
            | Command::DeleteLine
            | Command::MoveLine(_)
            | Command::JoinLines
            | Command::SortLines
            | Command::ToggleComment
            | Command::Indent
            | Command::Unindent
            | Command::Case(_)
            | Command::TrimTrailing
            | Command::ToggleCheck
            | Command::InsertDate => {
                self.transform(command);
                return operation::focus(EDITOR);
            }
            Command::Find | Command::Replace => return self.open_find(command),
            Command::FindNext | Command::FindPrevious => {
                if self.find.is_none() {
                    return self.command(Command::Find);
                }
                self.step(command == Command::FindNext);
            }
            Command::UseSelection => self.use_selection(),
            Command::GoToLine => {
                self.goto = Some(String::new());
                return operation::focus(GOTO_ID);
            }
            Command::QuickOpen => return self.open_finder(finder::Mode::Files),
            Command::Symbols => return self.open_finder(finder::Mode::Symbols),
            Command::SearchFolder => return self.open_finder(finder::Mode::Search),
            Command::ToggleSidebar
            | Command::ToggleStatusBar
            | Command::ToggleIslands
            | Command::ToggleMonospace
            | Command::ToggleSpaces
            | Command::ToggleAutoIndent
            | Command::ToggleAutoPair
            | Command::ToggleRestore
            | Command::ToggleTrimOnSave => self.toggle_pref(command),
            Command::ToggleAutoHideStatus => {
                self.prefs.auto_hide_status = !self.prefs.auto_hide_status;
                self.store_prefs();
                self.track_status();
            }
            Command::TogglePreview => self.preview = !self.preview,
            Command::ToggleFocus => {
                self.focus = !self.focus;
                return operation::focus(EDITOR);
            }
            Command::ZoomIn => self.zoom = (self.zoom + 1.0).min(72.0 - self.prefs.font_size),
            Command::ZoomOut => self.zoom = (self.zoom - 1.0).max(6.0 - self.prefs.font_size),
            Command::ZoomReset => self.zoom = 0.0,
            Command::FullScreen => return Task::done(Message::Window(WindowAction::ToggleFullscreen)),
            Command::ToggleHidden => {
                self.prefs.hidden_files = !self.prefs.hidden_files;
                self.store_prefs();
                return self.refresh_tree();
            }
            Command::RefreshTree => return self.refresh_tree(),
            Command::Syntax => self.open_nested(MenuKind::Syntax),
            Command::TabWidths => self.open_nested(MenuKind::TabWidths),
            Command::Endings => self.open_nested(MenuKind::Endings),
            Command::SetLanguage(language) => self.set_language(language),
            Command::TabWidth(width) => {
                self.prefs.tab_width = width.clamp(1, 16);
                self.store_prefs();
            }
            Command::FontSize(size) => {
                self.prefs.font_size = f32::from(size).clamp(6.0, 72.0);
                self.zoom = 0.0;
                self.store_prefs();
            }
            Command::SetEnding(ending) => self.set_ending(ending),
            Command::Statistics => return self.show(DialogKind::Statistics),
            Command::Settings => return self.show(DialogKind::Settings),
            Command::Shortcuts => return self.show(DialogKind::Shortcuts),
            Command::About => return self.show(DialogKind::About),
            Command::NextTab | Command::PreviousTab => self.cycle_tab(command),
            Command::SelectTab(index) => self.select(index),
            Command::MoveTab(step) => self.move_tab(self.active, self.active.saturating_add_signed(step)),
            Command::MenuBar if self.shell_menu => {}
            Command::MenuBar => {
                let at = self.bar_point(Bar::File);
                let kind = if crate::chrome::compact(self) { MenuKind::Compact } else { MenuKind::Bar(Bar::File) };
                self.open_menu(kind, at, true);
            }
            Command::ContextMenu => self.open_context_menu(),
            Command::TreeOpen | Command::TreeShow | Command::TreeCopyPath => return self.tree_command(command),
        }
        Task::none()
    }

    fn open_recent(&mut self, index: usize) -> Task<Message> {
        match self.recent.get(index).cloned() {
            Some(path) if path.is_dir() => self.open_folder(path),
            Some(path) if path.exists() => self.open_path(path),
            Some(path) => {
                self.recent.retain(|known| *known != path);
                self.tell(format!("{}: {}", Text::Missing.text(self.lang), path.display()));
                Task::none()
            }
            None => Task::none(),
        }
    }

    fn cut_or_copy(&mut self, command: Command) -> Task<Message> {
        let Some(doc) = self.doc_mut() else { return Task::none() };
        let range = doc.selected();
        if range.is_empty() {
            return Task::none();
        }
        let text = doc.text[range.clone()].to_string();
        if command == Command::Cut {
            doc.replace(range, "", Kind::Other);
        }
        Task::batch([clipboard::write(text), operation::focus(EDITOR)])
    }

    fn newline(&mut self) {
        let auto = self.prefs.auto_indent;
        if let Some(doc) = self.doc_mut() {
            let range = doc.selected();
            if doc.language() == Language::Markdown
                && range.is_empty()
                && let Some(change) = edit::continue_list(&doc.text, range.start)
            {
                doc.replace(change.range, &change.text, Kind::Other);
                doc.place(change.select);
                return;
            }
            let text = edit::newline(&doc.text, range.start, auto);
            let at = range.start + text.len();
            doc.replace(range, &text, Kind::Other);
            doc.place(at..at);
        }
    }

    fn set_language(&mut self, language: Option<Language>) {
        if let Some(doc) = self.doc_mut() {
            doc.pinned = language;
            if language.is_none() {
                doc.redetect();
            }
            doc.highlighted = u64::MAX;
        }
    }

    fn set_ending(&mut self, ending: Ending) {
        if let Some(doc) = self.doc_mut()
            && doc.ending != ending
        {
            doc.ending = ending;
            doc.saved = u64::MAX;
        }
    }

    fn toggle_pref(&mut self, command: Command) {
        let prefs = &mut self.prefs;
        let flag = match command {
            Command::ToggleSidebar => &mut prefs.sidebar,
            Command::ToggleStatusBar => &mut prefs.status_bar,
            Command::ToggleIslands => &mut prefs.status_islands,
            Command::ToggleMonospace => &mut prefs.monospace,
            Command::ToggleSpaces => &mut prefs.spaces,
            Command::ToggleAutoIndent => &mut prefs.auto_indent,
            Command::ToggleAutoPair => &mut prefs.auto_pair,
            Command::ToggleRestore => &mut prefs.restore_session,
            Command::ToggleTrimOnSave => &mut prefs.trim_on_save,
            _ => return,
        };
        *flag = !*flag;
        self.store_prefs();
    }

    pub(super) fn store_prefs(&mut self) {
        if let Err(error) = config::save(&self.prefs) {
            self.tell(format!("{}: {error}", Text::SaveFailed.text(self.lang)));
        }
    }

    fn transform(&mut self, command: Command) {
        let indent = self.indent();
        let Some(doc) = self.doc_mut() else { return };
        let selection = doc.selected();
        let language = doc.language();
        let caret = selection.is_empty().then_some(selection.start);
        let change = match command {
            Command::DuplicateLine => Some(edit::duplicate(&doc.text, &selection)),
            Command::DeleteLine => Some(edit::delete_lines(&doc.text, &selection)),
            Command::MoveLine(up) => edit::move_lines(&doc.text, &selection, up),
            Command::JoinLines => edit::join_lines(&doc.text, &selection),
            Command::SortLines => edit::sort_lines(&doc.text, &selection),
            Command::ToggleComment => edit::toggle_comment(&doc.text, &selection, language),
            Command::ToggleCheck if language == Language::Markdown => edit::toggle_check(&doc.text, &selection),
            Command::Indent => Some(edit::indent(&doc.text, &selection, indent)),
            Command::Unindent => edit::unindent(&doc.text, &selection, indent),
            Command::Case(case) => edit::change_case(&doc.text, &selection, case),
            Command::TrimTrailing => edit::trim_trailing(&doc.text).map(|text| {
                let caret = document::offset(&text, document::position(&doc.text, selection.start));
                edit::Change { range: 0..doc.text.len(), text, select: caret..caret }
            }),
            Command::InsertDate => {
                let text = date_time();
                let at = selection.start + text.len();
                Some(edit::Change { range: selection, text, select: at..at })
            }
            _ => None,
        };
        let change = match (change, caret, command) {
            (Some(change), Some(caret), Command::ToggleComment | Command::Unindent) => {
                Some(edit::keep_caret(change, caret, true))
            }
            (Some(change), Some(caret), Command::JoinLines) => Some(edit::keep_caret(change, caret, false)),
            (change, ..) => change,
        };
        if let Some(change) = change {
            doc.replace(change.range, &change.text, Kind::Other);
            doc.place(change.select);
        }
    }
}
