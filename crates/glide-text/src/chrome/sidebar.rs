use glide_sdk::Tone;
use glide_sdk::theme::{R3, SP2};
use glide_sdk::widget::{Icon, compact_button, empty_note, empty_state, heading_row, icon_button, pane, scrollable};
use iced::border::Radius;
use iced::widget::{column, mouse_area};
use iced::{Element, Fill, Padding};

use super::SIDEBAR;
use crate::app::{App, Command, Message};
use crate::i18n::Key;

fn tree_row<'a>(app: &'a App, node: &'a crate::tree::Node) -> Element<'a, Message> {
    let current = app.doc().and_then(|doc| doc.path.as_deref()) == Some(node.entry.path.as_path());
    let folder = node.entry.folder;
    let row = glide_sdk::widget::tree_row(
        &app.paint,
        node.depth,
        folder.then_some(node.expanded),
        if folder { Icon::Folder } else { Icon::File },
        node.entry.name.as_str(),
        current,
        Message::TreeClicked(node.entry.path.clone()),
    );
    mouse_area(row).on_right_press(Message::TreeMenu(node.entry.path.clone())).into()
}

pub(super) fn sidebar(app: &App) -> Element<'_, Message> {
    let paint = app.paint;
    let body: Element<'_, Message> = if let Some(tree) = &app.tree {
        let action = |glyph, key: Key, command| {
            icon_button(&paint, glyph, key.text(app.lang), Some(Message::Command(command)), false)
        };
        let title = heading_row(
            &paint,
            tree.title(),
            vec![
                action(Icon::Refresh, Key::Refresh, Command::RefreshTree),
                action(Icon::Close, Key::CloseFolder, Command::CloseFolder),
            ],
        );
        let rows: Vec<Element<'_, Message>> = tree.nodes.iter().map(|node| tree_row(app, node)).collect();
        let list: Element<'_, Message> = if tree.loaded && rows.is_empty() {
            empty_note(&paint, Icon::Folder, "", Key::EmptyFolder.text(app.lang))
        } else {
            scrollable(&paint, iced::widget::column(rows).padding(Padding::from([0.0, SP2]))).height(Fill).into()
        };
        column![title, list].into()
    } else {
        let open = Some(Message::Command(Command::OpenFolder));
        let button = compact_button(&paint, Key::OpenFolderButton.text(app.lang), Tone::Neutral, open);
        empty_state(&paint, Icon::Folder, "", Key::NoFolder.text(app.lang), Some(button))
    };
    let bottom_left = if app.edge_to_edge() || app.status_visible() { 0.0 } else { R3 };
    pane(paint.sidebar_bg(), Radius::default().bottom_left(bottom_left), body).width(SIDEBAR).into()
}
