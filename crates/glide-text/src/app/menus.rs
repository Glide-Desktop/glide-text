use std::path::PathBuf;

use glide_app::menubar;
use glide_sdk::anim::Reveal;
use glide_sdk::theme::motion;
use iced::widget::operation;
use iced::{Point, Task, clipboard};

use super::system::show_in_files;
use super::{App, Command, EDITOR, Message};
use crate::config::Preferences;
use crate::document::{Document, Ending};
use crate::i18n::{Key as Text, Lang};
use crate::syntax::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    File,
    Edit,
    View,
    Search,
    Format,
    Help,
}

impl Bar {
    pub const ALL: [Self; 6] = [Self::File, Self::Edit, Self::View, Self::Search, Self::Format, Self::Help];

    #[must_use]
    pub const fn key(self) -> Text {
        match self {
            Self::File => Text::File,
            Self::Edit => Text::Edit,
            Self::View => Text::View,
            Self::Search => Text::Search,
            Self::Format => Text::Format,
            Self::Help => Text::Help,
        }
    }

    pub(super) fn step(self, forward: bool) -> Self {
        let index = Self::ALL.iter().position(|bar| *bar == self).unwrap_or(0);
        let count = Self::ALL.len();
        Self::ALL[if forward { (index + 1) % count } else { (index + count - 1) % count }]
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum MenuKind {
    Bar(Bar),
    Compact,
    Context,
    Syntax,
    TabWidths,
    Endings,
    Recent,
    Tree(PathBuf),
    Tab(u64),
}

#[derive(Debug, Clone)]
pub struct Menu {
    pub kind: MenuKind,
    pub at: Point,
    pub selected: Option<usize>,
    pub reveal: Reveal,
}

impl Menu {
    fn new(kind: MenuKind, at: Point, selected: Option<usize>) -> Self {
        let mut reveal = Reveal::closed().with_eases(motion::ease_out, motion::ease_io);
        reveal.open(motion::t2());
        Self { kind, at, selected, reveal }
    }
}

pub type Item = glide_sdk::menu::Item<Command>;

#[derive(Debug, PartialEq)]
pub(super) struct Basis {
    lang: Lang,
    prefs: Preferences,
    recent: Vec<PathBuf>,
    document: Option<(Option<Language>, Language, Ending)>,
    states: [bool; 14],
}

impl App {
    pub(super) fn menu_basis(&self) -> Basis {
        let doc = self.doc();
        Basis {
            lang: self.lang,
            prefs: self.prefs.clone(),
            recent: self.recent.clone(),
            document: doc.map(|doc| (doc.pinned, doc.detected, doc.ending)),
            states: [
                doc.is_some_and(|doc| doc.path.is_some()),
                doc.is_some_and(Document::dirty),
                doc.is_some_and(Document::has_selection),
                doc.is_some_and(|doc| doc.history.can_undo()),
                doc.is_some_and(|doc| doc.history.can_redo()),
                doc.is_some_and(Document::previewable),
                self.docs.iter().any(Document::dirty),
                self.docs.len() > 1,
                self.closed.is_empty(),
                self.tree.is_some(),
                self.previewing(),
                self.zoom != 0.0,
                self.focus,
                self.window.frame == super::Frame::Fullscreen,
            ],
        }
    }

    pub(super) fn publish_menu(&mut self) {
        let Some(publisher) = &self.publisher else { return };
        let basis = Some(self.menu_basis());
        if self.published == basis {
            return;
        }
        let (menu, commands) = crate::chrome::export_menu(self);
        publisher.set(menu);
        self.exported = commands;
        self.published = basis;
    }

    pub(super) fn on_menu_bar(&mut self, event: menubar::Event) -> Task<Message> {
        match event {
            menubar::Event::Ready(publisher) => {
                self.publisher = Some(publisher);
                self.published = None;
            }
            menubar::Event::Shown(shown) => {
                self.shell_menu = shown;
                if shown
                    && self.menu.as_ref().is_some_and(|menu| matches!(menu.kind, MenuKind::Bar(_) | MenuKind::Compact))
                {
                    self.dismiss_menu();
                }
            }
            menubar::Event::Activated(id) => {
                let command = usize::try_from(id).ok().and_then(|id| self.exported.get(id.checked_sub(1)?)).copied();
                if let Some(command) = command {
                    return Task::batch([self.command(command), operation::focus(EDITOR)]);
                }
            }
        }
        Task::none()
    }

    pub(super) fn open_tab_menu(&mut self, index: usize) {
        if let Some(id) = self.docs.get(index).map(|doc| doc.id) {
            self.open_menu(MenuKind::Tab(id), self.pointer.get(), false);
        }
    }

    pub(super) fn press_bar(&mut self, bar: Bar) {
        let kind = if crate::chrome::compact(self) { MenuKind::Compact } else { MenuKind::Bar(bar) };
        if self.menu.as_ref().is_some_and(|menu| menu.kind == kind && menu.reveal.is_open()) {
            self.dismiss_menu();
        } else {
            let at = self.bar_point(bar);
            self.open_menu(kind, at, false);
        }
    }

    pub(super) fn hover_bar(&mut self, bar: Bar) {
        if self.menu.as_ref().is_some_and(|menu| matches!(menu.kind, MenuKind::Bar(open) if open != bar)) {
            let at = self.bar_point(bar);
            self.open_menu(MenuKind::Bar(bar), at, false);
        }
    }

    pub(super) fn press_status(&mut self, kind: MenuKind, x: f32) {
        if self.menu.as_ref().is_some_and(|menu| menu.kind == kind) {
            self.dismiss_menu();
        } else {
            let lift = if self.status_floating() { crate::chrome::ISLAND_LIFT } else { crate::chrome::STATUS };
            let at = Point::new(x, self.window.size.height - lift);
            self.open_menu(kind, at, false);
        }
    }

    pub(super) fn settle_reveals(&mut self) {
        if let Some(menu) = &mut self.menu {
            menu.reveal.settle(motion::t2());
        }
        if self.menu.take_if(|menu| !menu.reveal.is_open() && !menu.reveal.is_visible(motion::t2())).is_some() {
            self.track_status();
        }
        if let Some(dialog) = &mut self.dialog {
            dialog.reveal.settle(motion::t2());
        }
        if let Some(dialog) = &mut self.closing {
            dialog.reveal.settle(motion::t2());
        }
        self.closing.take_if(|dialog| !dialog.reveal.is_visible(motion::t2()));
    }

    pub(super) fn track_status(&mut self) {
        let near = self.status_zone()(self.pointer.get());
        let pinned = self
            .menu
            .as_ref()
            .is_some_and(|menu| matches!(menu.kind, MenuKind::Syntax | MenuKind::TabWidths | MenuKind::Endings));
        if near || pinned || !self.prefs.auto_hide_status {
            self.status_reveal.open(motion::t2());
        } else {
            self.status_reveal.close(motion::t2());
        }
    }

    pub(super) fn open_menu(&mut self, kind: MenuKind, at: Point, keyboard: bool) {
        let selected = keyboard.then_some(0);
        self.menu = Some(Menu::new(kind, at, selected));
        self.track_status();
    }

    pub(super) fn open_nested(&mut self, kind: MenuKind) {
        let at = self.menu.as_ref().map_or(Point::new(8.0, crate::chrome::HEADER), |menu| menu.at);
        self.open_menu(kind, at, self.menu.as_ref().is_some_and(|menu| menu.selected.is_some()));
    }

    pub(super) fn bar_point(&self, bar: Bar) -> Point {
        Point::new(crate::chrome::bar_x(self, bar), crate::chrome::HEADER - 2.0)
    }

    pub(super) fn dismiss_menu(&mut self) {
        if let Some(menu) = &mut self.menu {
            menu.reveal.close(motion::t2());
        }
    }

    pub(super) fn menu_tab(&self) -> Option<u64> {
        match self.menu.as_ref().filter(|menu| menu.reveal.is_open())?.kind {
            MenuKind::Tab(id) => Some(id),
            _ => None,
        }
    }

    #[must_use]
    pub fn menu_open(&self) -> bool {
        self.menu.as_ref().is_some_and(|menu| menu.reveal.is_open())
    }

    pub(super) fn open_context_menu(&mut self) {
        let pointer = self.pointer.get();
        let at = if pointer == Point::ORIGIN {
            Point::new(self.window.size.width / 2.0 - 120.0, self.window.size.height / 3.0)
        } else {
            pointer
        };
        self.open_menu(MenuKind::Context, at, true);
    }

    pub(super) fn tree_command(&mut self, command: Command) -> Task<Message> {
        let Some(MenuKind::Tree(path)) = self.menu.as_ref().map(|menu| menu.kind.clone()) else {
            return Task::none();
        };
        match command {
            Command::TreeOpen => self.handle(Message::TreeClicked(path)),
            Command::TreeShow => {
                show_in_files(path);
                Task::none()
            }
            _ => clipboard::write(path.display().to_string()),
        }
    }
}
