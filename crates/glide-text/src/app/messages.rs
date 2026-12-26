use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use glide_app::menubar;
use glide_sdk::chooser::{Chosen, Purpose};
use glide_sdk::window::Action as WindowAction;
use iced::Point;
use iced::keyboard::{self};
use iced::widget::{markdown, text_editor::Action};

use super::{Bar, MenuKind};
use crate::document::{Decoded, Ending, LoadError};
use crate::edit::Case;
use crate::finder::{self};
use crate::syntax::{Language, Lines};
use crate::tree::Entry;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    New,
    NewWindow,
    Open,
    OpenFolder,
    Recent,
    OpenRecent(usize),
    ClearRecent,
    Save,
    SaveAs,
    SaveAll,
    Revert,
    ShowInFiles,
    CopyPath,
    Close,
    CloseTab(usize),
    CloseOthers,
    CloseRight,
    CloseSaved,
    CloseAll,
    ReopenClosed,
    Tabs,
    CloseFolder,
    CloseWindow,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    DuplicateLine,
    DeleteLine,
    MoveLine(bool),
    JoinLines,
    SortLines,
    ToggleComment,
    Indent,
    Unindent,
    Newline,
    Case(Case),
    TrimTrailing,
    InsertDate,
    ToggleCheck,
    Find,
    Replace,
    FindNext,
    FindPrevious,
    UseSelection,
    GoToLine,
    ToggleSidebar,
    ToggleStatusBar,
    ToggleIslands,
    ToggleAutoHideStatus,
    ToggleMonospace,
    TogglePreview,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    FullScreen,
    ToggleHidden,
    RefreshTree,
    Syntax,
    SetLanguage(Option<Language>),
    ToggleSpaces,
    TabWidths,
    TabWidth(usize),
    ToggleAutoIndent,
    ToggleAutoPair,
    ToggleRestore,
    FontSize(u16),
    ToggleFocus,
    QuickOpen,
    Symbols,
    SearchFolder,
    Endings,
    SetEnding(Ending),
    ToggleTrimOnSave,
    Statistics,
    Settings,
    Shortcuts,
    About,
    NextTab,
    PreviousTab,
    SelectTab(usize),
    MoveTab(isize),
    MenuBar,
    ContextMenu,
    TreeOpen,
    TreeShow,
    TreeCopyPath,
}

#[derive(Debug, Clone)]
pub enum FinderMessage {
    Input(String),
    Pick(usize),
    Submit,
    Step(bool),
    Close,
    Filled(u64, Vec<finder::Entry>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Save,
    Discard,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Toggle {
    Case,
    Word,
    Regex,
}

#[derive(Debug, Clone)]
pub enum Message {
    Prefs(glide_config::service::Values),
    Edit(Action),
    Command(Command),
    Escape,
    Key(keyboard::Event, bool),
    Loaded(PathBuf, Result<Decoded, LoadError>),
    Reloaded(u64, Result<Decoded, LoadError>),
    Restored(u64, Result<Decoded, LoadError>),
    Chosen(Purpose, Chosen),
    SaveTo(u64, Chosen),
    Saved(u64, PathBuf, u64, Result<SystemTime, String>),
    Highlighted(u64, u64, Language, Arc<Lines>),
    Listed(PathBuf, u64, Result<Vec<Entry>, String>),
    TreeClicked(PathBuf),
    TreeMenu(PathBuf),
    TabPressed(usize),
    TabMenu(usize),
    Reopened(Vec<String>),
    TabHovered(Option<usize>),
    TabMoved(usize, usize),
    BarPressed(Bar),
    BarHovered(Bar),
    StatusMenu(MenuKind, f32),
    MenuHovered(usize),
    Dismiss,
    FindInput(String),
    ReplaceInput(String),
    FindSubmit,
    FindToggle(Toggle),
    FindClose,
    ToggleReplace,
    ReplaceOne,
    ReplaceAll,
    GotoInput(String),
    GotoSubmit,
    Finder(FinderMessage),
    Dialog(Answer),
    Disk(bool),
    Pasted(Option<String>),
    Link(markdown::Uri),
    TableScrolled(f32),
    Pointer(Point),
    Tick,
    Stamped(Vec<(u64, Option<SystemTime>, Option<SystemTime>)>),
    Frame,
    Window(WindowAction),
    Dropped(PathBuf),
    Handles(Option<menubar::Handles>),
    MenuBar(menubar::Event),
    CloseRequested,
    Noop,
}
