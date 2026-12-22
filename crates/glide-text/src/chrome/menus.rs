use crate::app::{App, Bar, Command, Item, MenuKind, shortcut_label};
use crate::document::{Document, Ending};
use crate::edit::Case;
use crate::i18n::Key;
use crate::icons::Icon as Glyph;
use crate::syntax::Language;

fn labelled(label: String, command: Command, enabled: bool, on: Option<bool>) -> Item {
    let mut item = Item::action(label, command).enabled(enabled);
    if let Some(on) = on {
        item = item.checked(on);
    }
    if opens_more(command) { item.cascades() } else { item }
}

pub(super) fn action(app: &App, key: Key, command: Command, enabled: bool) -> Item {
    let item = labelled(key.text(app.lang).to_string(), command, enabled, None);
    match shortcut_label(command) {
        Some(chord) => item.shortcut(chord),
        None => item,
    }
}

fn check(app: &App, key: Key, command: Command, on: bool, enabled: bool) -> Item {
    action(app, key, command, enabled).checked(on)
}

fn drawn(app: &App, glyph: Glyph, key: Key, command: Command, enabled: bool) -> Item {
    action(app, key, command, enabled).glyph(glyph.handle())
}

fn commentable(doc: &Document) -> bool {
    doc.language().line_comment().is_some() || doc.language().block_comment().is_some()
}

#[allow(clippy::too_many_lines)] // The whole menu bar as one table, so menus and shortcuts read side by side
pub(super) fn bar_items(app: &App, bar: Bar) -> Vec<Item> {
    let doc = app.doc();
    let selection = doc.is_some_and(|doc| !doc.selected().is_empty());
    let path = doc.is_some_and(|doc| doc.path.is_some());
    let has = doc.is_some();
    match bar {
        Bar::File => vec![
            action(app, Key::New, Command::New, true),
            action(app, Key::NewWindow, Command::NewWindow, true),
            Item::Separator,
            action(app, Key::Open, Command::Open, true),
            action(app, Key::OpenFolder, Command::OpenFolder, true),
            action(app, Key::OpenRecent, Command::Recent, !app.recent.is_empty()),
            action(app, Key::ReopenClosed, Command::ReopenClosed, !app.closed.is_empty()),
            Item::Separator,
            action(app, Key::Save, Command::Save, has),
            action(app, Key::SaveAs, Command::SaveAs, has),
            action(app, Key::SaveAll, Command::SaveAll, app.docs.iter().any(Document::dirty)),
            action(app, Key::Revert, Command::Revert, path && doc.is_some_and(Document::dirty)),
            Item::Separator,
            action(app, Key::ShowInFiles, Command::ShowInFiles, path),
            action(app, Key::CopyPath, Command::CopyPath, path),
            Item::Separator,
            action(app, Key::CloseTab, Command::Close, has),
            action(app, Key::CloseOthers, Command::CloseOthers, app.docs.len() > 1),
            action(app, Key::CloseAll, Command::CloseAll, has),
            action(app, Key::CloseFolder, Command::CloseFolder, app.tree.is_some()),
            action(app, Key::CloseWindow, Command::CloseWindow, true),
        ],
        Bar::Edit => vec![
            action(app, Key::Undo, Command::Undo, doc.is_some_and(|doc| doc.history.can_undo())),
            action(app, Key::Redo, Command::Redo, doc.is_some_and(|doc| doc.history.can_redo())),
            Item::Separator,
            action(app, Key::Cut, Command::Cut, selection),
            action(app, Key::Copy, Command::Copy, selection),
            action(app, Key::Paste, Command::Paste, has),
            action(app, Key::SelectAll, Command::SelectAll, has),
            Item::Separator,
            action(app, Key::DuplicateLine, Command::DuplicateLine, has),
            action(app, Key::DeleteLine, Command::DeleteLine, has),
            action(app, Key::MoveLineUp, Command::MoveLine(true), has),
            action(app, Key::MoveLineDown, Command::MoveLine(false), has),
            action(app, Key::JoinLines, Command::JoinLines, has),
            action(app, Key::SortLines, Command::SortLines, selection),
            Item::Separator,
            action(app, Key::ToggleComment, Command::ToggleComment, doc.is_some_and(commentable)),
            action(
                app,
                Key::ToggleCheck,
                Command::ToggleCheck,
                doc.is_some_and(|doc| doc.language() == Language::Markdown),
            ),
            action(app, Key::Indent, Command::Indent, has),
            action(app, Key::Unindent, Command::Unindent, has),
            Item::Separator,
            action(app, Key::Uppercase, Command::Case(Case::Upper), has),
            action(app, Key::Lowercase, Command::Case(Case::Lower), has),
            action(app, Key::TitleCase, Command::Case(Case::Title), has),
            action(app, Key::InvertCase, Command::Case(Case::Invert), has),
            Item::Separator,
            action(app, Key::TrimTrailing, Command::TrimTrailing, has),
            action(app, Key::InsertDate, Command::InsertDate, has),
        ],
        Bar::View => vec![
            check(app, Key::Sidebar, Command::ToggleSidebar, app.prefs.sidebar, true),
            check(app, Key::StatusBar, Command::ToggleStatusBar, app.prefs.status_bar, true),
            check(app, Key::Islands, Command::ToggleIslands, app.prefs.status_islands, app.prefs.status_bar),
            check(
                app,
                Key::AutoHideStatus,
                Command::ToggleAutoHideStatus,
                app.prefs.auto_hide_status,
                app.prefs.status_bar && app.prefs.status_islands,
            ),
            Item::Separator,
            check(app, Key::Monospace, Command::ToggleMonospace, app.prefs.monospace, true),
            check(app, Key::Preview, Command::TogglePreview, app.previewing(), doc.is_some_and(Document::previewable)),
            Item::Separator,
            action(app, Key::ZoomIn, Command::ZoomIn, true),
            action(app, Key::ZoomOut, Command::ZoomOut, true),
            action(app, Key::ZoomReset, Command::ZoomReset, app.zoom != 0.0),
            Item::Separator,
            check(app, Key::HiddenFiles, Command::ToggleHidden, app.prefs.hidden_files, true),
            action(app, Key::Refresh, Command::RefreshTree, app.tree.is_some()),
            Item::Separator,
            check(app, Key::Focus, Command::ToggleFocus, app.focus, true),
            check(app, Key::FullScreen, Command::FullScreen, app.window.frame == crate::app::Frame::Fullscreen, true),
        ],
        Bar::Search => vec![
            action(app, Key::Find, Command::Find, has),
            action(app, Key::Replace, Command::Replace, has),
            Item::Separator,
            action(app, Key::FindNext, Command::FindNext, has),
            action(app, Key::FindPrevious, Command::FindPrevious, has),
            action(app, Key::UseSelection, Command::UseSelection, selection),
            Item::Separator,
            action(app, Key::GoToLine, Command::GoToLine, has),
            Item::Separator,
            action(app, Key::GoToTab, Command::Tabs, has),
            action(app, Key::QuickOpen, Command::QuickOpen, true),
            action(app, Key::GoToSymbol, Command::Symbols, has),
            action(app, Key::SearchFolder, Command::SearchFolder, true),
        ],
        Bar::Format => {
            let language = doc.map_or(Language::Plain, Document::language);
            let ending = doc.map_or(Ending::Lf, |doc| doc.ending);
            vec![
                labelled(format!("{} {}", Key::Syntax.text(app.lang), language.name()), Command::Syntax, has, None),
                Item::Separator,
                check(app, Key::SpacesForTabs, Command::ToggleSpaces, app.prefs.spaces, true),
                labelled(
                    format!("{}: {}", Key::TabWidth.text(app.lang), app.prefs.tab_width),
                    Command::TabWidths,
                    true,
                    None,
                ),
                check(app, Key::AutoIndent, Command::ToggleAutoIndent, app.prefs.auto_indent, true),
                check(app, Key::AutoPair, Command::ToggleAutoPair, app.prefs.auto_pair, true),
                Item::Separator,
                labelled(format!("{} {}", Key::LineEndings.text(app.lang), ending.name()), Command::Endings, has, None),
                check(app, Key::TrimOnSave, Command::ToggleTrimOnSave, app.prefs.trim_on_save, true),
                Item::Separator,
                action(app, Key::Statistics, Command::Statistics, has),
                action(app, Key::Settings, Command::Settings, true),
            ]
        }
        Bar::Help => {
            vec![action(app, Key::Shortcuts, Command::Shortcuts, true), action(app, Key::About, Command::About, true)]
        }
    }
}

#[must_use]
pub fn menu_items(app: &App, kind: &MenuKind) -> Vec<Item> {
    match kind {
        MenuKind::Bar(bar) => bar_items(app, *bar),
        MenuKind::Compact => Bar::ALL
            .into_iter()
            .flat_map(|bar| std::iter::once(Item::heading(bar.key().text(app.lang))).chain(bar_items(app, bar)))
            .collect(),
        MenuKind::Context => context_items(app),
        MenuKind::Tab(id) => tab_items(app, *id),
        MenuKind::Syntax => syntax_items(app),
        MenuKind::TabWidths => tab_width_items(app),
        MenuKind::Endings => ending_items(app),
        MenuKind::Recent => recent_items(app),
        MenuKind::Tree(_) => tree_items(app),
    }
}

fn context_items(app: &App) -> Vec<Item> {
    let doc = app.doc();
    let selection = doc.is_some_and(|doc| !doc.selected().is_empty());
    vec![
        drawn(app, Glyph::Undo, Key::Undo, Command::Undo, doc.is_some_and(|doc| doc.history.can_undo())),
        drawn(app, Glyph::Redo, Key::Redo, Command::Redo, doc.is_some_and(|doc| doc.history.can_redo())),
        Item::Separator,
        drawn(app, Glyph::Cut, Key::Cut, Command::Cut, selection),
        drawn(app, Glyph::Copy, Key::Copy, Command::Copy, selection),
        drawn(app, Glyph::Paste, Key::Paste, Command::Paste, true),
        drawn(app, Glyph::SelectAll, Key::SelectAll, Command::SelectAll, true),
        Item::Separator,
        drawn(app, Glyph::Comment, Key::ToggleComment, Command::ToggleComment, doc.is_some_and(commentable)),
        drawn(app, Glyph::Duplicate, Key::DuplicateLine, Command::DuplicateLine, true),
        drawn(app, Glyph::Upper, Key::Uppercase, Command::Case(Case::Upper), true),
        drawn(app, Glyph::Lower, Key::Lowercase, Command::Case(Case::Lower), true),
        Item::Separator,
        drawn(app, Glyph::Find, Key::UseSelection, Command::UseSelection, selection),
        labelled(Key::Syntax.text(app.lang).to_string(), Command::Syntax, true, None).glyph(Glyph::Code.handle()),
    ]
}

fn tab_items(app: &App, id: u64) -> Vec<Item> {
    let at = app.docs.iter().position(|doc| doc.id == id);
    let path = at.is_some_and(|at| app.docs[at].path.is_some());
    let last = at.is_none_or(|at| at + 1 >= app.docs.len());
    let label = |key: Key| key.text(app.lang).to_string();
    vec![
        labelled(label(Key::CloseTab), Command::Close, at.is_some(), None).glyph(Glyph::Close.handle()),
        labelled(label(Key::CloseOthers), Command::CloseOthers, app.docs.len() > 1, None)
            .glyph(Glyph::CloseOthers.handle()),
        labelled(label(Key::CloseRight), Command::CloseRight, !last, None).glyph(Glyph::CloseRight.handle()),
        labelled(label(Key::CloseSaved), Command::CloseSaved, app.docs.iter().any(|doc| !doc.dirty()), None)
            .glyph(Glyph::CloseSaved.handle()),
        labelled(label(Key::CloseAll), Command::CloseAll, true, None).glyph(Glyph::CloseAll.handle()),
        Item::Separator,
        labelled(label(Key::CopyPath), Command::CopyPath, path, None).glyph(Glyph::Path.handle()),
        labelled(label(Key::ShowInFiles), Command::ShowInFiles, path, None).glyph(Glyph::Folder.handle()),
    ]
}

fn syntax_items(app: &App) -> Vec<Item> {
    let doc = app.doc();
    let pinned = doc.and_then(|doc| doc.pinned);
    let detected = doc.map_or(Language::Plain, |doc| doc.detected);
    let mut items = vec![
        labelled(
            format!("{} ({})", Key::Automatic.text(app.lang), detected.name()),
            Command::SetLanguage(None),
            true,
            Some(pinned.is_none()),
        )
        .glyph(Glyph::Code.handle()),
        Item::Separator,
    ];
    items.extend(Language::ALL.into_iter().map(|language| {
        let glyph = if language == Language::Plain { Glyph::File } else { Glyph::Code };
        labelled(
            language.name().to_string(),
            Command::SetLanguage(Some(language)),
            true,
            Some(pinned == Some(language)),
        )
        .glyph(glyph.handle())
    }));
    items
}

fn tab_width_items(app: &App) -> Vec<Item> {
    let mut items: Vec<Item> = [2, 4, 8]
        .into_iter()
        .map(|width| {
            labelled(width.to_string(), Command::TabWidth(width), true, Some(app.prefs.tab_width == width))
                .glyph(Glyph::Indent.handle())
        })
        .collect();
    items.push(Item::Separator);
    items.push(
        check(app, Key::SpacesForTabs, Command::ToggleSpaces, app.prefs.spaces, true).glyph(Glyph::Check.handle()),
    );
    items
}

fn ending_items(app: &App) -> Vec<Item> {
    let ending = app.doc().map_or(Ending::Lf, |doc| doc.ending);
    let row = |key: Key, kind: Ending| {
        labelled(key.text(app.lang).to_string(), Command::SetEnding(kind), true, Some(ending == kind))
            .glyph(Glyph::Ending.handle())
    };
    vec![row(Key::UnixEndings, Ending::Lf), row(Key::WindowsEndings, Ending::CrLf)]
}

fn recent_items(app: &App) -> Vec<Item> {
    if app.recent.is_empty() {
        return vec![labelled(Key::NoRecent.text(app.lang).to_string(), Command::ClearRecent, false, None)];
    }
    let mut items: Vec<Item> = app
        .recent
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let name =
                path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned());
            labelled(name, Command::OpenRecent(index), true, None).glyph(Glyph::File.handle())
        })
        .collect();
    items.push(Item::Separator);
    items.push(
        labelled(Key::ClearRecent.text(app.lang).to_string(), Command::ClearRecent, true, None)
            .glyph(Glyph::Clear.handle()),
    );
    items
}

fn tree_items(app: &App) -> Vec<Item> {
    let row = |glyph: Glyph, key: Key, command| {
        labelled(key.text(app.lang).to_string(), command, true, None).glyph(glyph.handle())
    };
    vec![
        row(Glyph::Open, Key::OpenItem, Command::TreeOpen),
        row(Glyph::Folder, Key::ShowInFiles, Command::TreeShow),
        row(Glyph::Path, Key::CopyPath, Command::TreeCopyPath),
        Item::Separator,
        row(Glyph::Refresh, Key::Refresh, Command::RefreshTree),
    ]
}

#[must_use]
pub fn menu_actions(app: &App, kind: &MenuKind) -> Vec<Command> {
    menu_items(app, kind).iter().filter_map(Item::message).copied().collect()
}

pub(super) fn opens_more(command: Command) -> bool {
    matches!(command, Command::Recent | Command::Syntax | Command::TabWidths | Command::Endings)
}

fn submenu_of(command: Command) -> Option<MenuKind> {
    match command {
        Command::Recent => Some(MenuKind::Recent),
        Command::Syntax => Some(MenuKind::Syntax),
        Command::TabWidths => Some(MenuKind::TabWidths),
        Command::Endings => Some(MenuKind::Endings),
        _ => None,
    }
}

fn nested(app: &App, items: Vec<Item>) -> Vec<Item> {
    items
        .into_iter()
        .filter(|item| !matches!(item, Item::Heading(_)))
        .map(|item| {
            if let Item::Action { label, message, enabled, .. } = &item
                && let Some(kind) = submenu_of(*message)
            {
                let children = nested(app, menu_items(app, &kind));
                let enabled = *enabled && !children.is_empty();
                return Item::submenu(label.trim_end_matches('…'), children).enabled(enabled);
            }
            item
        })
        .collect()
}

#[must_use]
pub(crate) fn export_menu(app: &App) -> (Vec<glide_app::menubar::Entry>, Vec<Command>) {
    let menus: Vec<glide_sdk::menu::Menu<Command>> = Bar::ALL
        .into_iter()
        .map(|bar| glide_sdk::menu::Menu::new(bar.key().text(app.lang), nested(app, bar_items(app, bar))))
        .collect();
    glide_sdk::menu::export(&menus)
}
