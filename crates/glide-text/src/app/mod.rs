mod commands;
mod dialogs;
mod files;
mod finding;
mod menus;
mod messages;
mod searching;
mod session;
mod shortcuts;
mod system;
mod tabs;
#[cfg(test)]
mod tests;
mod upkeep;

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use glide_app::menubar;
use glide_sdk::Paint;
use glide_sdk::anim::{Lingering, Reveal};
use glide_sdk::look::Look;
use glide_sdk::theme::motion;
use glide_sdk::window::{Action as WindowAction, Window};
use iced::keyboard::{self, Modifiers};
use iced::widget::{markdown, operation};
use iced::{Point, Subscription, Task};

use crate::config::{self, Preferences, Session, SessionTab};
use crate::document::Document;
use crate::edit::Indent;
use crate::finder::Finder;
use crate::i18n::{Key as Text, Lang};
use crate::syntax::{Marks, Palette, Settings};
use crate::tree::Tree;
use session::claim_primary;
use system::{intern, tilde};

pub use dialogs::{After, Dialog, DialogKind};
pub(crate) use finding::FINDER_ID;
pub use menus::{Bar, Item, Menu, MenuKind};
pub use messages::{Answer, Command, FinderMessage, Message, Toggle};
pub use searching::FindBar;
pub use session::parse_args;
pub use shortcuts::{binding, shortcut, shortcut_label};

pub use glide_sdk::window::Frame;
pub const EDITOR: &str = "glide-text-editor";
pub const FIND_ID: &str = "glide-text-find";
pub(crate) const REPLACE_ID: &str = "glide-text-replace";
pub(crate) const GOTO_ID: &str = "glide-text-goto";

pub struct App {
    pub paint: Paint,
    pub lang: Lang,
    look: Look,
    pub prefs: Preferences,
    pub docs: Vec<Document>,
    pub active: usize,
    next_id: u64,
    pub tree: Option<Tree>,
    pub menu: Option<Menu>,
    pub find: Option<FindBar>,
    pub goto: Option<String>,
    pub(crate) find_hold: Lingering<crate::chrome::FindView>,
    pub goto_hold: Lingering<String>,
    pub info_hold: Lingering<bool>,
    pub dialog: Option<Dialog>,
    pub closing: Option<Dialog>,
    pub notice: Option<(String, Instant)>,
    pub window: Window,
    pub hovered_tab: Option<usize>,
    pub zoom: f32,
    pub preview: bool,
    pub focus: bool,
    pub finder: Option<Finder>,
    pub status_reveal: Reveal,
    finder_latest: Arc<std::sync::atomic::AtomicU64>,
    pending_jump: Option<(PathBuf, usize)>,
    pub markdown: Option<(u64, u64, Vec<markdown::Item>)>,
    pub table: Option<crate::table::Table>,
    pub table_offset: f32,
    in_flight: HashSet<u64>,
    pub recent: Vec<PathBuf>,
    modifiers: Modifiers,
    pub pointer: glide_sdk::pointer::PointerCell,
    primary: Option<std::fs::File>,
    marked: u64,
    handles: Option<menubar::Handles>,
    publisher: Option<menubar::Publisher>,
    pub shell_menu: bool,
    exported: Vec<Command>,
    published: Option<menus::Basis>,
    session_mark: u64,
    session_at: Instant,
    queue: Vec<u64>,
    after: Option<After>,
    batch: Vec<u64>,
    pub(crate) closed: Vec<PathBuf>,
    reverting: HashSet<u64>,
    restoring: Vec<(u64, SessionTab)>,
}

impl App {
    pub fn new() -> (Self, Task<Message>) {
        let (fresh, paths) = parse_args(std::env::args_os().skip(1));
        let paths: Vec<PathBuf> = paths.into_iter().map(|path| std::path::absolute(&path).unwrap_or(path)).collect();
        let primary = if fresh { None } else { claim_primary() };
        Self::launch(primary, &paths)
    }

    pub fn launch(primary: Option<std::fs::File>, paths: &[PathBuf]) -> (Self, Task<Message>) {
        let look = Look::load();
        motion::set_scale(look.motion_scale);
        let prefs = config::load();
        let session =
            if primary.is_some() && prefs.restore_session { config::load_session() } else { Session::default() };
        let mut app = Self {
            paint: look.paint(),
            lang: look.lang(),
            look,
            prefs,
            docs: Vec::new(),
            active: 0,
            next_id: 1,
            tree: None,
            menu: None,
            find: None,
            goto: None,
            find_hold: Lingering::default(),
            goto_hold: Lingering::default(),
            info_hold: Lingering::default(),
            dialog: None,
            closing: None,
            notice: None,
            window: Window::default(),
            hovered_tab: None,
            zoom: 0.0,
            preview: false,
            focus: false,
            finder: None,
            status_reveal: Reveal::closed().with_ease(motion::ease_out),
            finder_latest: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            pending_jump: None,
            markdown: None,
            table: None,
            table_offset: 0.0,
            in_flight: HashSet::new(),
            recent: session.recent.clone(),
            modifiers: Modifiers::empty(),
            pointer: glide_sdk::pointer::PointerCell::default(),
            primary,
            marked: 0,
            handles: None,
            publisher: None,
            shell_menu: false,
            exported: Vec::new(),
            published: None,
            session_mark: 0,
            session_at: Instant::now(),
            queue: Vec::new(),
            after: None,
            batch: Vec::new(),
            closed: Vec::new(),
            reverting: HashSet::new(),
            restoring: Vec::new(),
        };
        let mut tasks = vec![app.restore(&session, paths)];
        for path in paths {
            tasks.push(app.open_path(path.clone()));
        }
        if app.docs.is_empty() && app.restoring.is_empty() && !paths.iter().any(|path| path.is_file() || !path.exists())
        {
            app.new_document();
        }
        tasks.push(operation::focus(EDITOR));
        tasks.push(glide_sdk::window::handles().map(Message::Handles));
        (app, Task::batch(tasks))
    }

    #[must_use]
    pub fn doc(&self) -> Option<&Document> {
        self.docs.get(self.active)
    }

    fn doc_mut(&mut self) -> Option<&mut Document> {
        self.docs.get_mut(self.active)
    }

    fn index_of(&self, id: u64) -> Option<usize> {
        self.docs.iter().position(|doc| doc.id == id)
    }

    fn index_of_path(&self, path: &Path) -> Option<usize> {
        self.docs.iter().position(|doc| doc.path.as_deref() == Some(path))
    }

    #[must_use]
    pub fn untitled(&self) -> &'static str {
        Text::Untitled.text(self.lang)
    }

    #[must_use]
    pub(crate) fn doc_name(&self, doc: &Document) -> String {
        doc.name(self.untitled())
    }

    #[must_use]
    pub const fn window_focused(&self) -> bool {
        self.window.focused
    }

    #[must_use]
    pub fn edge_to_edge(&self) -> bool {
        self.window.edge_to_edge()
    }

    #[must_use]
    pub fn font(&self) -> iced::Font {
        match (&self.prefs.font_family, self.prefs.monospace) {
            (Some(family), true) => iced::Font::with_name(intern(family)),
            (_, true) => crate::MONO,
            (_, false) => iced::Font::DEFAULT,
        }
    }

    #[must_use]
    pub fn font_size(&self) -> f32 {
        (self.prefs.font_size + self.zoom).clamp(6.0, 72.0)
    }

    #[must_use]
    pub fn settings(&self, doc: &Document) -> Settings {
        let (marks, marked) = match &self.find {
            Some(find) if find.doc == doc.id => (Arc::clone(&find.marks), find.marked),
            _ => (Arc::new(Marks::new()), 0),
        };
        Settings {
            lines: Arc::clone(&doc.lines),
            revision: doc.paint,
            palette: Palette::new(&self.paint.tokens, self.font()),
            marks,
            marked,
        }
    }

    #[must_use]
    pub fn indent(&self) -> Indent {
        Indent { spaces: self.prefs.spaces, width: self.prefs.tab_width }
    }

    #[must_use]
    pub fn previewing(&self) -> bool {
        self.preview && self.doc().is_some_and(Document::previewable)
    }

    #[must_use]
    pub fn title(&self) -> String {
        match self.doc() {
            Some(doc) => {
                let dirty = if doc.dirty() { "• " } else { "" };
                format!("{dirty}{} — {}", self.doc_name(doc), Text::AppName.text(self.lang))
            }
            None => Text::AppName.text(self.lang).to_string(),
        }
    }

    #[must_use]
    pub fn subtitle(&self) -> Option<String> {
        Some(tilde(self.doc()?.path.as_deref()?.parent()?))
    }

    #[must_use]
    pub fn iced_theme(&self) -> iced::Theme {
        self.paint.iced_theme()
    }

    #[must_use]
    pub fn view(&self) -> iced::Element<'_, Message> {
        crate::chrome::view(self)
    }

    #[must_use]
    pub fn reveal(opened: Instant) -> f32 {
        let duration = motion::t2();
        if duration.is_zero() {
            return 1.0;
        }
        motion::E_OUT.ease((opened.elapsed().as_secs_f32() / duration.as_secs_f32()).min(1.0))
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.handle(message);
        let highlight = self.schedule();
        self.refresh_find();
        self.refresh_marks();
        self.refresh_preview();
        self.publish_menu();
        Task::batch([task, highlight])
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Prefs(values) => self.prefs = config::Preferences::from_values(&values),
            Message::Edit(action) => self.edit_text(action),
            Message::Command(command) => return self.command(command),
            Message::Escape => return self.escape(),
            Message::Key(event, captured) => return self.on_key(&event, captured),
            Message::Loaded(path, result) => return self.loaded(path, result),
            Message::Reloaded(id, result) => self.reloaded(id, result),
            Message::Restored(id, result) => self.restored(id, result),
            Message::Chosen(purpose, chosen) => return self.chosen(purpose, chosen),
            Message::SaveTo(id, chosen) => return self.save_to(id, chosen),
            Message::Saved(id, path, generation, result) => return self.saved(id, &path, generation, result),
            Message::Highlighted(id, revision, language, lines) => self.highlighted(id, revision, language, lines),
            Message::Listed(folder, generation, result) => return self.listed(&folder, generation, result),
            Message::TreeClicked(path) => return self.click_tree(path),
            Message::TreeMenu(path) => self.open_menu(MenuKind::Tree(path), self.pointer.get(), false),
            Message::TabPressed(index) => {
                self.select(index);
                return operation::focus(EDITOR);
            }
            Message::TabMenu(index) => self.open_tab_menu(index),
            Message::Reopened(args) => {
                let (_, paths) = parse_args(args.into_iter().map(OsString::from));
                return Task::batch(paths.into_iter().map(|path| self.open_path(path)).collect::<Vec<_>>());
            }
            Message::TabHovered(index) => self.hovered_tab = index,
            Message::TabMoved(from, to) => self.move_tab(from, to),
            Message::BarPressed(bar) => self.press_bar(bar),
            Message::BarHovered(bar) => self.hover_bar(bar),
            Message::StatusMenu(kind, x) => self.press_status(kind, x),
            Message::MenuHovered(index) => {
                if let Some(menu) = &mut self.menu {
                    menu.selected = Some(index);
                }
            }
            Message::Dismiss => self.dismiss_menu(),
            Message::FindInput(_)
            | Message::ReplaceInput(_)
            | Message::FindSubmit
            | Message::FindToggle(_)
            | Message::FindClose
            | Message::ToggleReplace
            | Message::ReplaceOne
            | Message::ReplaceAll => return self.on_find(message),
            Message::GotoInput(text) => self.goto = Some(text),
            Message::GotoSubmit => return self.go_to(),
            Message::Finder(message) => return self.on_finder(message),
            Message::Dialog(answer) => return self.answer(answer),
            Message::Disk(reload) => return self.answer_disk_change(reload),
            Message::Pasted(text) => self.pasted(text),
            Message::Link(uri) => return self.follow_link(&uri),
            Message::Pointer(point) => {
                self.pointer.set(point);
                self.track_status();
            }
            Message::Dropped(path) => {
                if path.is_dir() {
                    return self.open_folder(path);
                }
                return self.open_path(path);
            }
            Message::TableScrolled(offset) => self.table_offset = offset,
            Message::Tick => self.tick(),
            Message::Stamped(stamps) => return self.stamped(stamps),
            Message::Frame => self.settle_reveals(),
            Message::Window(action) => {
                if matches!(action, WindowAction::Drag | WindowAction::ToggleMaximize) {
                    self.dismiss_menu();
                }
            }
            Message::CloseRequested => return self.request_window_close(),
            Message::Handles(handles) => self.handles = handles,
            Message::MenuBar(event) => return self.on_menu_bar(event),
            Message::Noop => {}
        }
        Task::none()
    }

    fn tell(&mut self, text: String) {
        self.notice = Some((text, Instant::now()));
    }

    pub fn follow_look(&mut self, look: &Look, paint: Paint) {
        self.look = look.clone();
        self.paint = paint;
        self.lang = look.lang();
    }

    pub fn follow_window(&mut self, window: Window) -> Task<Message> {
        let regained = window.focused && !self.window.focused;
        self.window = window;
        if regained { self.refresh_tree() } else { Task::none() }
    }

    #[must_use]
    pub(crate) fn sidebar_visible(&self) -> bool {
        self.prefs.sidebar && !self.focus && self.window.size.width >= crate::chrome::SIDEBAR_MIN_WINDOW
    }

    #[must_use]
    pub(crate) fn status_visible(&self) -> bool {
        self.prefs.status_bar && !self.focus && !self.prefs.status_islands
    }

    #[must_use]
    pub(crate) fn status_floating(&self) -> bool {
        self.prefs.status_bar && !self.focus && self.prefs.status_islands
    }

    pub(crate) fn status_zone(&self) -> impl Fn(Point) -> bool + 'static {
        let sidebar = if self.sidebar_visible() { crate::chrome::SIDEBAR + 1.0 } else { 0.0 };
        let top = self.window.size.height - crate::chrome::ISLAND_ZONE;
        move |at: Point| at.x >= sidebar && at.y >= top
    }

    fn path_of(&self, id: Option<u64>) -> Option<PathBuf> {
        self.docs.get(self.index_of(id?)?)?.path.clone()
    }
}

impl glide_sdk::App for App {
    type Message = Message;

    fn new(_: &mut glide_sdk::Shell<Message>) -> (Self, Task<Message>) {
        Self::new()
    }

    fn title(&self, _: &glide_sdk::Shell<Message>) -> String {
        Self::title(self)
    }

    fn update(&mut self, message: Message, shell: &mut glide_sdk::Shell<Message>) -> Task<Message> {
        if let Message::Window(action) = message {
            shell.window_action(action);
        }
        Self::update(self, message)
    }

    fn view<'a>(&'a self, _: &'a glide_sdk::Shell<Message>) -> iced::Element<'a, Message> {
        Self::view(self)
    }

    fn subscription(&self) -> Subscription<Message> {
        Self::subscription(self)
    }

    fn close_requested(&mut self, _: &mut glide_sdk::Shell<Message>) -> Task<Message> {
        self.request_window_close()
    }

    fn window_changed(&mut self, shell: &mut glide_sdk::Shell<Message>) -> Task<Message> {
        self.follow_window(*shell.window())
    }

    fn key(&mut self, event: &keyboard::Event, captured: bool, _: &mut glide_sdk::Shell<Message>) -> Task<Message> {
        Self::update(self, Message::Key(event.clone(), captured))
    }

    fn paint(&self, _: &glide_sdk::Shell<Message>) -> Paint {
        self.paint
    }

    fn look_changed(&mut self, shell: &mut glide_sdk::Shell<Message>) -> Task<Message> {
        self.follow_look(shell.look(), *shell.paint());
        Task::none()
    }

    fn reopened(&mut self, args: Vec<String>, _: &mut glide_sdk::Shell<Message>) -> Task<Message> {
        Self::update(self, Message::Reopened(args))
    }
}
