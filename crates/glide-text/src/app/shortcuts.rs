use iced::Task;
use iced::keyboard::{
    self, Key, Modifiers,
    key::{Code, Named, Physical},
};
use iced::widget::{
    operation,
    text_editor::{Binding, KeyPress, Status},
};

use super::{Answer, App, Command, DialogKind, EDITOR, FinderMessage, MenuKind, Message};
use crate::document::Hazard;
use crate::edit::Case;

#[must_use]
pub fn shortcut(key: &Key, physical: Physical, modifiers: Modifiers) -> Option<Command> {
    let (ctrl, shift, alt) = (modifiers.control(), modifiers.shift(), modifiers.alt());
    if modifiers.logo() {
        return None;
    }
    if let Key::Named(named) = key.as_ref() {
        return match (named, ctrl, shift, alt) {
            (Named::F3, false, false, false) => Some(Command::FindNext),
            (Named::F3, false, true, false) => Some(Command::FindPrevious),
            (Named::Enter, true, false, false) => Some(Command::ToggleCheck),
            (Named::F9, false, false, false) => Some(Command::ToggleSidebar),
            (Named::F10, false, false, false) => Some(Command::MenuBar),
            (Named::F10, false, true, false) | (Named::ContextMenu, _, _, _) => Some(Command::ContextMenu),
            (Named::F11, false, false, false) => Some(Command::FullScreen),
            (Named::Tab | Named::PageDown, true, false, false) => Some(Command::NextTab),
            (Named::Tab, true, true, false) | (Named::PageUp, true, false, false) => Some(Command::PreviousTab),
            (Named::PageDown, true, true, false) => Some(Command::MoveTab(1)),
            (Named::PageUp, true, true, false) => Some(Command::MoveTab(-1)),
            (Named::ArrowUp, false, false, true) => Some(Command::MoveLine(true)),
            (Named::ArrowDown, false, false, true) => Some(Command::MoveLine(false)),
            _ => None,
        };
    }
    if let Physical::Code(code) = physical {
        let punctuation = match (code, ctrl, shift, alt) {
            (Code::Slash, true, false, false) => Some(Command::ToggleComment),
            (Code::Slash, true, true, false) => Some(Command::Shortcuts),
            (Code::Comma, true, false, false) => Some(Command::Settings),
            (Code::BracketRight, true, false, false) => Some(Command::Indent),
            (Code::BracketLeft, true, false, false) => Some(Command::Unindent),
            (Code::Equal | Code::NumpadAdd, true, _, false) => Some(Command::ZoomIn),
            (Code::Minus | Code::NumpadSubtract, true, false, false) => Some(Command::ZoomOut),
            (Code::Digit0 | Code::Numpad0, true, false, false) => Some(Command::ZoomReset),
            (Code::Digit1, false, false, true) => Some(Command::SelectTab(0)),
            (Code::Digit2, false, false, true) => Some(Command::SelectTab(1)),
            (Code::Digit3, false, false, true) => Some(Command::SelectTab(2)),
            (Code::Digit4, false, false, true) => Some(Command::SelectTab(3)),
            (Code::Digit5, false, false, true) => Some(Command::SelectTab(4)),
            (Code::Digit6, false, false, true) => Some(Command::SelectTab(5)),
            (Code::Digit7, false, false, true) => Some(Command::SelectTab(6)),
            (Code::Digit8, false, false, true) => Some(Command::SelectTab(7)),
            (Code::Digit9, false, false, true) => Some(Command::SelectTab(8)),
            _ => None,
        };
        if punctuation.is_some() {
            return punctuation;
        }
    }
    let latin = key.to_latin(physical)?.to_ascii_lowercase();
    let command = match (latin, ctrl, shift, alt) {
        ('n', true, false, false) => Command::New,
        ('n', true, true, false) => Command::NewWindow,
        ('o', true, false, false) => Command::Open,
        ('o', true, true, false) => Command::OpenFolder,
        ('s', true, false, false) => Command::Save,
        ('s', true, true, false) => Command::SaveAs,
        ('s', true, false, true) => Command::SaveAll,
        ('w', true, false, false) => Command::Close,
        ('w', true, true, false) | ('q', true, false, false) => Command::CloseWindow,
        ('w', true, false, true) => Command::CloseOthers,
        ('t', true, true, false) => Command::ReopenClosed,
        ('a', true, true, false) => Command::Tabs,
        ('z', true, false, false) => Command::Undo,
        ('z', true, true, false) | ('y', true, false, false) => Command::Redo,
        ('d', true, false, false) => Command::DeleteLine,
        ('d', true, true, false) => Command::DuplicateLine,
        ('j', true, false, false) => Command::JoinLines,
        ('u', true, false, false) => Command::Case(Case::Upper),
        ('u', true, true, false) => Command::Case(Case::Lower),
        ('f', true, false, false) => Command::Find,
        ('h', true, false, false) => Command::Replace,
        ('g', true, false, false) => Command::FindNext,
        ('g', true, true, false) => Command::FindPrevious,
        ('e', true, false, false) => Command::UseSelection,
        ('i' | 'l', true, false, false) => Command::GoToLine,
        ('p', true, false, true) => Command::TogglePreview,
        ('p', true, false, false) => Command::QuickOpen,
        ('r', true, false, false) => Command::Symbols,
        ('f', true, true, false) => Command::SearchFolder,
        ('d', true, false, true) => Command::ToggleFocus,
        _ => return None,
    };
    Some(command)
}

#[must_use]
pub fn shortcut_label(command: Command) -> Option<&'static str> {
    Some(match command {
        Command::New => "Ctrl+N",
        Command::NewWindow => "Ctrl+Shift+N",
        Command::Open => "Ctrl+O",
        Command::OpenFolder => "Ctrl+Shift+O",
        Command::Save => "Ctrl+S",
        Command::SaveAs => "Ctrl+Shift+S",
        Command::SaveAll => "Ctrl+Alt+S",
        Command::Close => "Ctrl+W",
        Command::CloseOthers => "Ctrl+Alt+W",
        Command::ReopenClosed => "Ctrl+Shift+T",
        Command::Tabs => "Ctrl+Shift+A",
        Command::CloseWindow => "Ctrl+Q",
        Command::Undo => "Ctrl+Z",
        Command::Redo => "Ctrl+Shift+Z",
        Command::Cut => "Ctrl+X",
        Command::Copy => "Ctrl+C",
        Command::Paste => "Ctrl+V",
        Command::SelectAll => "Ctrl+A",
        Command::DuplicateLine => "Ctrl+Shift+D",
        Command::DeleteLine => "Ctrl+D",
        Command::MoveLine(true) => "Alt+↑",
        Command::MoveLine(false) => "Alt+↓",
        Command::JoinLines => "Ctrl+J",
        Command::ToggleComment => "Ctrl+/",
        Command::ToggleCheck => "Ctrl+Enter",
        Command::Indent => "Ctrl+]",
        Command::Unindent => "Ctrl+[",
        Command::Case(Case::Upper) => "Ctrl+U",
        Command::Case(Case::Lower) => "Ctrl+Shift+U",
        Command::Find => "Ctrl+F",
        Command::Replace => "Ctrl+H",
        Command::FindNext => "Ctrl+G",
        Command::FindPrevious => "Ctrl+Shift+G",
        Command::UseSelection => "Ctrl+E",
        Command::GoToLine => "Ctrl+I",
        Command::ToggleSidebar => "F9",
        Command::TogglePreview => "Ctrl+Alt+P",
        Command::ToggleFocus => "Ctrl+Alt+D",
        Command::QuickOpen => "Ctrl+P",
        Command::Symbols => "Ctrl+R",
        Command::SearchFolder => "Ctrl+Shift+F",
        Command::ZoomIn => "Ctrl++",
        Command::ZoomOut => "Ctrl+−",
        Command::ZoomReset => "Ctrl+0",
        Command::FullScreen => "F11",
        Command::Shortcuts => "Ctrl+?",
        Command::Settings => "Ctrl+,",
        Command::NextTab => "Ctrl+Tab",
        Command::PreviousTab => "Ctrl+Shift+Tab",
        Command::MenuBar => "F10",
        _ => return None,
    })
}

#[must_use]
pub fn binding(press: KeyPress) -> Option<Binding<Message>> {
    if !matches!(press.status, Status::Focused { .. }) {
        return None;
    }
    if let Some(command) = shortcut(&press.key, press.physical_key, press.modifiers) {
        return Some(Binding::Custom(Message::Command(command)));
    }
    let plain = !press.modifiers.control() && !press.modifiers.alt() && !press.modifiers.logo();
    match press.key.as_ref() {
        Key::Named(Named::Tab) if plain => Some(Binding::Custom(Message::Command(if press.modifiers.shift() {
            Command::Unindent
        } else {
            Command::Indent
        }))),
        Key::Named(Named::Enter) if plain => Some(Binding::Custom(Message::Command(Command::Newline))),
        Key::Named(Named::Escape) => Some(Binding::Custom(Message::Noop)),
        _ => Binding::from_key_press(press),
    }
}

impl App {
    pub(super) fn escape(&mut self) -> Task<Message> {
        if self.menu_open() {
            self.dismiss_menu();
            return Task::none();
        }
        if self.dialog.is_some() {
            return self.answer(Answer::Cancel);
        }
        if self.finder.is_some() {
            self.close_finder();
            return operation::focus(EDITOR);
        }
        if self.goto.take().is_some() {
            return operation::focus(EDITOR);
        }
        if self.find.take().is_some() {
            return operation::focus(EDITOR);
        }
        if self.focus {
            self.focus = false;
        }
        Task::none()
    }

    pub(super) fn on_key(&mut self, event: &keyboard::Event, captured: bool) -> Task<Message> {
        let keyboard::Event::KeyPressed { key, physical_key, modifiers, .. } = event else {
            if let keyboard::Event::ModifiersChanged(modifiers) = event {
                self.modifiers = *modifiers;
            }
            return Task::none();
        };
        if self.dialog.is_some() {
            return match key.as_ref() {
                Key::Named(Named::Escape) => self.answer(Answer::Cancel),
                Key::Named(Named::Enter) => {
                    let answer = match self.dialog.as_ref().map(|dialog| &dialog.kind) {
                        Some(DialogKind::Unsaved { .. } | DialogKind::Encoding { hazard: Hazard::Suspect, .. }) => {
                            Answer::Save
                        }
                        _ => Answer::Cancel,
                    };
                    self.answer(answer)
                }
                _ => Task::none(),
            };
        }
        if self.menu_open()
            && let Some(task) = self.menu_key(key)
        {
            return task;
        }
        if let Key::Named(Named::Escape) = key.as_ref() {
            return self.escape();
        }
        if self.finder.is_some()
            && let Key::Named(arrow @ (Named::ArrowDown | Named::ArrowUp)) = key.as_ref()
        {
            return self.on_finder(FinderMessage::Step(arrow == Named::ArrowDown));
        }
        if captured {
            return Task::none();
        }
        match shortcut(key, *physical_key, *modifiers) {
            Some(command) => self.command(command),
            None => Task::none(),
        }
    }

    fn menu_key(&mut self, key: &Key) -> Option<Task<Message>> {
        let menu = self.menu.as_ref()?;
        let kind = menu.kind.clone();
        let actions = crate::chrome::menu_actions(self, &kind);
        match key.as_ref() {
            Key::Named(Named::ArrowDown | Named::ArrowUp) => {
                let down = matches!(key.as_ref(), Key::Named(Named::ArrowDown));
                let count = actions.len();
                if let Some(menu) = &mut self.menu
                    && count > 0
                {
                    menu.selected = Some(match menu.selected {
                        None if down => 0,
                        None => count - 1,
                        Some(at) if down => (at + 1) % count,
                        Some(at) => (at + count - 1) % count,
                    });
                }
                Some(Task::none())
            }
            Key::Named(Named::ArrowLeft | Named::ArrowRight) => {
                let MenuKind::Bar(bar) = kind else { return Some(Task::none()) };
                let next = bar.step(matches!(key.as_ref(), Key::Named(Named::ArrowRight)));
                let at = self.bar_point(next);
                self.open_menu(MenuKind::Bar(next), at, true);
                Some(Task::none())
            }
            Key::Named(Named::Enter | Named::Space) => {
                let command = menu.selected.and_then(|at| actions.get(at).copied());
                Some(command.map_or_else(Task::none, |command| self.command(command)))
            }
            Key::Named(Named::Escape) => {
                self.dismiss_menu();
                Some(operation::focus(EDITOR))
            }
            Key::Named(Named::Tab) => Some(Task::none()),
            _ => None,
        }
    }
}
