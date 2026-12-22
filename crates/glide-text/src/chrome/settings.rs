use glide_sdk::Paint;
use glide_sdk::theme::SP3;
use glide_sdk::widget::shortcut_list;
use iced::Element;
use iced::widget::column;

use super::menus::bar_items;
use crate::app::{App, Bar, Command, Item, Message};
use crate::i18n::Key;

pub(super) fn shortcut_rows(app: &App, paint: &Paint) -> Element<'static, Message> {
    let sections = Bar::ALL
        .into_iter()
        .map(|bar| {
            let items = bar_items(app, bar)
                .into_iter()
                .filter_map(|item| match item {
                    Item::Action { label, shortcut: Some(shortcut), .. } => Some((label, shortcut)),
                    _ => None,
                })
                .collect();
            (bar.key().text(app.lang).to_string(), items)
        })
        .collect();
    shortcut_list(paint, sections)
}

fn setting(app: &App, key: Key, command: Command, on: bool, enabled: bool) -> Element<'_, Message> {
    let toggle = enabled.then_some(move |_: bool| Message::Command(command));
    glide_sdk::widget::switch_row(&app.paint, key.text(app.lang), None, on, toggle)
}

pub(super) fn settings_body(app: &App) -> Element<'_, Message> {
    use glide_sdk::widget::{Group, ListRow};
    let prefs = &app.prefs;
    let lang = app.lang;
    let size = prefs.font_size.round() as u16;
    let font_size = glide_sdk::widget::stepper(
        &app.paint,
        size,
        (size > 6).then(|| size - 1),
        (size < 72).then(|| size + 1),
        |size| Message::Command(Command::FontSize(size)),
    );
    let tab_width =
        glide_sdk::widget::segmented(&app.paint, &[(2, "2"), (4, "4"), (8, "8")], prefs.tab_width, |width| {
            Message::Command(Command::TabWidth(width))
        });
    let row = |key: Key, control| ListRow::new(app.paint, key.text(lang)).suffix(control);
    let editor = Group::new(app.paint)
        .title(Key::SettingsEditor.text(lang))
        .push(row(Key::FontSize, font_size))
        .push(row(Key::TabWidth, tab_width))
        .push(setting(app, Key::SpacesForTabs, Command::ToggleSpaces, prefs.spaces, true))
        .push(setting(app, Key::AutoIndent, Command::ToggleAutoIndent, prefs.auto_indent, true))
        .push(setting(app, Key::AutoPair, Command::ToggleAutoPair, prefs.auto_pair, true))
        .push(setting(app, Key::TrimOnSave, Command::ToggleTrimOnSave, prefs.trim_on_save, true))
        .push(setting(app, Key::Monospace, Command::ToggleMonospace, prefs.monospace, true))
        .build();
    let window = Group::new(app.paint)
        .title(Key::SettingsWindow.text(lang))
        .push(setting(app, Key::Sidebar, Command::ToggleSidebar, prefs.sidebar, true))
        .push(setting(app, Key::StatusBar, Command::ToggleStatusBar, prefs.status_bar, true))
        .push(setting(app, Key::Islands, Command::ToggleIslands, prefs.status_islands, prefs.status_bar))
        .push(setting(
            app,
            Key::AutoHideStatus,
            Command::ToggleAutoHideStatus,
            prefs.auto_hide_status,
            prefs.status_bar && prefs.status_islands,
        ))
        .push(setting(app, Key::HiddenFiles, Command::ToggleHidden, prefs.hidden_files, true))
        .push(setting(app, Key::RestoreSession, Command::ToggleRestore, prefs.restore_session, true))
        .build();
    column![editor, window].spacing(SP3).into()
}
