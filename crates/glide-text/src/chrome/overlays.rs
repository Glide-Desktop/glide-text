use glide_sdk::theme::{R3, SP1, SP2, TextStyle, motion};
use glide_sdk::widget::{scrollable, stat_rows, text};
use glide_sdk::{Paint, Tone};
use iced::widget::{column, container, text_input};
use iced::{Element, Length, Padding};

use super::settings::{settings_body, shortcut_rows};
use super::{MENU_WIDTH, STATUS, menu_items};
use crate::app::{Answer, App, Dialog, DialogKind, FINDER_ID, FinderMessage, Menu, MenuKind, Message};
use crate::document::Hazard;
use crate::i18n::Key;

pub(super) fn menu_layer<'a>(app: &'a App, menu: &'a Menu) -> Element<'a, Message> {
    use glide_sdk::menu::{self, Event};
    let progress = menu.reveal.value(motion::t2()) as f32;
    let paint = app.paint.faded(progress);
    let items = menu_items(app, &menu.kind);
    let actionable = menu::actionable(&items);
    let selected = menu.selected.and_then(|at| actionable.get(at).copied());
    let width = menu::width(&items, MENU_WIDTH);
    let pops = !matches!(menu.kind, MenuKind::Bar(_) | MenuKind::Compact);
    let (at, size) = menu::place(menu.at, menu::height(&items), width, app.window.size, pops);
    let rows = menu::rows(&paint, &items, selected)
        .into_iter()
        .zip(&items)
        .enumerate()
        .map(|(index, (row, item))| {
            let hovered = actionable.iter().position(|row| *row == index);
            let command = item.message().copied();
            row.map(move |event| match (event, hovered, command) {
                (Event::Hovered(_), Some(position), _) => Message::MenuHovered(position),
                (Event::Picked(_), _, Some(command)) => Message::Command(command),
                (Event::Dismiss, ..) => Message::Dismiss,
                _ => Message::Noop,
            })
        })
        .collect();
    menu::layer(&paint, rows, at, size, progress, Some(Message::Dismiss))
}

type Choices<'a> = Vec<(&'a str, Tone, Option<Message>)>;
type DialogParts<'a> = (String, Element<'a, Message>, Choices<'a>, f32);

pub(super) fn finder_layer<'a>(app: &'a App, finder: &'a crate::finder::Finder) -> Element<'a, Message> {
    use crate::finder::Mode;
    let progress = finder.reveal.value(motion::t2()) as f32;
    let lang = app.lang;
    let hint = match finder.mode {
        Mode::Files => Key::QuickOpenHint,
        Mode::Symbols => Key::SymbolHint,
        Mode::Search => Key::SearchHint,
        Mode::Tabs => Key::TabsHint,
    };
    let input = glide_sdk::widget::search_input(
        &app.paint.faded(progress),
        text_input(hint.text(lang), &finder.query)
            .id(FINDER_ID)
            .on_input(|query| Message::Finder(FinderMessage::Input(query)))
            .on_submit(Message::Finder(FinderMessage::Submit)),
        None,
        "",
    );
    let empty = match (finder.busy, finder.mode, finder.query.is_empty()) {
        (true, _, _) => Key::Searching,
        (_, Mode::Symbols, _) => Key::NoSymbols,
        (_, Mode::Search, true) => Key::SearchHint,
        _ => Key::NoResults,
    };
    glide_sdk::overlay::finder(
        &app.paint,
        progress,
        input,
        &finder.rows(),
        finder.selected,
        empty.text(lang),
        |index| Message::Finder(FinderMessage::Pick(index)),
        Message::Finder(FinderMessage::Close),
        app.window.size,
        if app.edge_to_edge() { 0.0 } else { R3 },
    )
}

pub(super) fn dialog<'a>(app: &'a App, dialog: &'a Dialog) -> Element<'a, Message> {
    use glide_sdk::overlay::{dialog_buttons, dialog_card, modal};
    let progress = dialog.reveal.value(motion::t2()) as f32;
    let paint = app.paint.faded(progress);
    let (title, body, choices, width) = dialog_parts(app, &paint, dialog);
    let card = dialog_card(&paint, &title, Some(body), dialog_buttons(&paint, choices, None), width, app.window.size);
    modal(&paint, progress, card, None, if app.edge_to_edge() { 0.0 } else { R3 })
}

fn confirm_parts<'a>(
    ink: iced::Color, lang: crate::i18n::Lang, [title, body, action]: [Key; 3], (tone, answer): (Tone, Answer),
    width: f32,
) -> DialogParts<'a> {
    (
        title.text(lang).to_string(),
        text(body.text(lang), TextStyle::CALL).color(ink).into(),
        vec![
            (Key::Cancel.text(lang), Tone::Neutral, Some(Message::Dialog(Answer::Cancel))),
            (action.text(lang), tone, Some(Message::Dialog(answer))),
        ],
        width,
    )
}

fn dialog_parts<'a>(app: &'a App, paint: &Paint, dialog: &'a Dialog) -> DialogParts<'a> {
    let paint = *paint;
    let lang = app.lang;
    let close = || vec![(Key::Close.text(lang), Tone::Accent, Some(Message::Dialog(Answer::Cancel)))];
    match &dialog.kind {
        DialogKind::Revert(_) => confirm_parts(
            paint.fg_2(),
            lang,
            [Key::RevertTitle, Key::RevertBody, Key::RevertAction],
            (Tone::Danger, Answer::Discard),
            420.0,
        ),
        DialogKind::Encoding { hazard: Hazard::Convert, .. } => confirm_parts(
            paint.fg_2(),
            lang,
            [Key::ConvertTitle, Key::ConvertBody, Key::ConvertAction],
            (Tone::Danger, Answer::Save),
            460.0,
        ),
        DialogKind::Encoding { hazard: Hazard::Suspect, .. } => confirm_parts(
            paint.fg_2(),
            lang,
            [Key::SuspectTitle, Key::SuspectBody, Key::SuspectAction],
            (Tone::Accent, Answer::Save),
            460.0,
        ),
        DialogKind::Overwrite { .. } => confirm_parts(
            paint.fg_2(),
            lang,
            [Key::OverwriteTitle, Key::OverwriteBody, Key::OverwriteAction],
            (Tone::Danger, Answer::Save),
            460.0,
        ),
        DialogKind::Unsaved { docs, .. } => unsaved_parts(app, &paint, docs),
        DialogKind::About => (
            Key::AppName.text(lang).to_string(),
            column![
                text(Key::AboutBody.text(lang), TextStyle::CALL).color(paint.fg_2()),
                text(format!("glide-text {}", env!("CARGO_PKG_VERSION")), TextStyle::CAP).color(paint.fg_3()),
            ]
            .spacing(SP2)
            .into(),
            close(),
            400.0,
        ),
        DialogKind::Statistics => {
            let rows = app
                .doc()
                .map(|doc| {
                    let stats = crate::edit::stats(&doc.text);
                    [
                        (Key::Lines, stats.lines.to_string()),
                        (Key::WordsLong, stats.words.to_string()),
                        (Key::Characters, stats.characters.to_string()),
                        (Key::CharactersNoSpaces, stats.characters_without_spaces.to_string()),
                        (Key::Bytes, stats.bytes.to_string()),
                        (Key::Encoding, format!("{} · {}", doc.encoding.name(), doc.ending.name())),
                    ]
                    .into_iter()
                    .map(|(key, value)| (key.text(lang).to_string(), value))
                    .collect()
                })
                .unwrap_or_default();
            (Key::Statistics.text(lang).trim_end_matches('…').to_string(), stat_rows(&paint, rows), close(), 360.0)
        }
        DialogKind::Settings => (
            Key::Settings.text(lang).trim_end_matches('…').to_string(),
            scrollable(&paint, settings_body(app))
                .height(Length::Fixed((app.window.size.height - 220.0).clamp(120.0, 520.0)))
                .into(),
            close(),
            460.0,
        ),
        DialogKind::Shortcuts => (
            Key::Shortcuts.text(lang).to_string(),
            scrollable(&paint, container(shortcut_rows(app, &paint)).padding(Padding::from([0.0, SP2]).left(0.0)))
                .height(Length::Fixed((app.window.size.height - 220.0).clamp(120.0, 520.0)))
                .into(),
            close(),
            460.0,
        ),
    }
}

fn unsaved_parts<'a>(app: &'a App, paint: &Paint, docs: &[u64]) -> DialogParts<'a> {
    let lang = app.lang;
    let title = match docs {
        [id] => {
            let name = app.docs.iter().find(|doc| doc.id == *id).map(|doc| app.doc_name(doc)).unwrap_or_default();
            format!("{} «{name}»?", Key::UnsavedOne.text(lang))
        }
        _ => Key::UnsavedMany.text(lang).to_string(),
    };
    let mut body = column![text(Key::UnsavedBody.text(lang), TextStyle::CALL).color(paint.fg_2())].spacing(SP1);
    if docs.len() > 1 {
        for doc in app.docs.iter().filter(|doc| docs.contains(&doc.id)) {
            body = body.push(text(format!("• {}", app.doc_name(doc)), TextStyle::CALL));
        }
    }
    (
        title,
        body.into(),
        vec![
            (Key::DontSave.text(lang), Tone::Danger, Some(Message::Dialog(Answer::Discard))),
            (Key::Cancel.text(lang), Tone::Neutral, Some(Message::Dialog(Answer::Cancel))),
            (Key::Save.text(lang), Tone::Accent, Some(Message::Dialog(Answer::Save))),
        ],
        420.0,
    )
}

pub(super) fn notice<'a>(app: &'a App, message: &'a str, at: std::time::Instant) -> Element<'a, Message> {
    let pill = glide_sdk::overlay::toast_pill(&app.paint, App::reveal(at), message, None, None, app.window.size);
    let bottom = if app.status_visible() { STATUS } else { 0.0 };
    container(pill).padding(Padding::ZERO.bottom(bottom)).into()
}
