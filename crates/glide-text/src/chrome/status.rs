use glide_sdk::theme::{R3, SP2, TextStyle, motion};
use glide_sdk::widget::text;
use iced::Element;
use iced::border::Radius;

use super::{ISLAND, MENU_WIDTH, STATUS};
use crate::app::{App, MenuKind, Message};
use crate::i18n::Key;

pub(super) fn status_bar(app: &App) -> Element<'_, Message> {
    let (left, right) = status_parts(app, STATUS - 4.0);
    let corners =
        if app.edge_to_edge() { Radius::default() } else { Radius::default().bottom_left(R3).bottom_right(R3) };
    glide_sdk::widget::status_bar(&app.paint, left, right, corners)
}

type Parts<'a> = (Vec<Element<'a, Message>>, Vec<Element<'a, Message>>);

fn status_parts(app: &App, button: f32) -> Parts<'_> {
    use glide_sdk::widget::status_button;
    let paint = app.paint;
    let lang = app.lang;
    let mut left: Vec<Element<'_, Message>> = Vec::new();
    let mut right: Vec<Element<'_, Message>> = Vec::new();
    if let Some(doc) = app.doc() {
        let cursor = doc.cursor().position;
        let line_start =
            crate::document::offset(&doc.text, iced::widget::text_editor::Position { line: cursor.line, column: 0 });
        let caret = crate::document::offset(&doc.text, cursor);
        let column = doc.text[line_start..caret].chars().count() + 1;
        left.push(
            text(
                format!("{} {}, {} {column}", Key::Line.text(lang), cursor.line + 1, Key::Column.text(lang)),
                TextStyle::CAP,
            )
            .color(paint.fg_2())
            .into(),
        );
        let selected = doc.selected();
        if !selected.is_empty() {
            let count = doc.text[selected].chars().count();
            left.push(text(format!("{count} {}", Key::Selected.text(lang)), TextStyle::CAP).color(paint.fg_3()).into());
        }
        if doc.text.len() <= 2 * 1024 * 1024 {
            left.push(
                text(format!("{} {}", doc.words(), Key::Words.text(lang)), TextStyle::CAP).color(paint.fg_3()).into(),
            );
        }
        let language = if doc.pinned.is_some() {
            doc.language().name().to_string()
        } else {
            format!("{} · {}", doc.language().name(), Key::Detected.text(lang))
        };
        let indent = if app.prefs.spaces {
            format!("{}: {}", Key::Spaces.text(lang), app.prefs.tab_width)
        } else {
            format!("{}: {}", Key::Tabs.text(lang), app.prefs.tab_width)
        };
        let at = app.window.size.width - MENU_WIDTH - SP2;
        right.extend([
            status_button(&paint, language, Message::StatusMenu(MenuKind::Syntax, at), button),
            status_button(&paint, indent, Message::StatusMenu(MenuKind::TabWidths, at), button),
            status_button(&paint, doc.ending.name(), Message::StatusMenu(MenuKind::Endings, at), button),
            text(doc.encoding.name(), TextStyle::CAP).color(paint.fg_3()).into(),
        ]);
    }
    (left, right)
}

pub(super) fn status_islands(app: &App) -> Element<'_, Message> {
    let (left, right) = status_parts(app, ISLAND);
    let shown = if app.prefs.auto_hide_status { app.status_reveal.value(motion::t2()) as f32 } else { 1.0 };
    glide_sdk::widget::status_islands(&app.paint, app.paint.view_bg(), shown, ISLAND, left, right)
}
