use glide_sdk::Tone;
use glide_sdk::theme::{SP2, TextStyle};
use glide_sdk::widget::{Size, bar_strip, compact_button, flat_toggle_button, text, tooltip as tip};
use iced::widget::{Space, container, row, text_input};
use iced::{Alignment, Element, Fill};

use crate::app::{App, Command, FIND_ID, GOTO_ID, Message, REPLACE_ID, Toggle};
use crate::i18n::Key;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FindView {
    pub(super) query: crate::find::Query,
    replace: String,
    replacing: bool,
    pub(super) label: String,
    failed: bool,
}

pub(crate) fn find_view(app: &App) -> Option<FindView> {
    let find = app.find.as_ref()?;
    Some(FindView {
        query: find.query.clone(),
        replace: find.replace.clone(),
        replacing: find.replacing,
        label: app.find_label(),
        failed: find.error.is_some(),
    })
}

pub(super) fn find_bar<'a>(app: &'a App, find: &FindView) -> Element<'a, Message> {
    let paint = app.paint;
    let lang = app.lang;
    let input = text_input(Key::FindPlaceholder.text(lang), &find.query.text)
        .id(FIND_ID)
        .on_input(Message::FindInput)
        .on_submit(Message::FindSubmit);
    let mut bar = glide_sdk::widget::find_bar(&paint, input)
        .narrow(app.window.size.width < 760.0)
        .steps(
            (Message::Command(Command::FindPrevious), Key::FindPrevious.text(lang)),
            (Message::Command(Command::FindNext), Key::FindNext.text(lang)),
        )
        .toggle("Aa", Key::MatchCase.text(lang), find.query.case, Message::FindToggle(Toggle::Case))
        .toggle("W", Key::WholeWord.text(lang), find.query.word, Message::FindToggle(Toggle::Word))
        .toggle(".*", Key::Regex.text(lang), find.query.regex, Message::FindToggle(Toggle::Regex))
        .status(find.label.clone(), find.failed)
        .extra(tip(
            &paint,
            flat_toggle_button(&paint, "⇄", find.replacing, Size::Small, Some(|_| Message::ToggleReplace)),
            Key::ShowReplace.text(lang),
        ))
        .done(Key::Done.text(lang), Message::FindClose);
    if find.replacing {
        let replace = text_input(Key::ReplacePlaceholder.text(lang), &find.replace)
            .id(REPLACE_ID)
            .on_input(Message::ReplaceInput)
            .on_submit(Message::ReplaceOne);
        bar = bar.replace(
            replace,
            vec![(Key::ReplaceOne.text(lang), Message::ReplaceOne), (Key::ReplaceAll.text(lang), Message::ReplaceAll)],
        );
    }
    bar.into()
}

pub(super) fn goto_bar<'a>(app: &'a App, input: &str) -> Element<'a, Message> {
    let paint = app.paint;
    let line = app.doc().map_or(1, |doc| doc.cursor().position.line + 1);
    let total = app.doc().map_or(1, |doc| doc.text.matches('\n').count() + 1);
    let field = glide_sdk::widget::field(
        &paint,
        text_input(Key::LinePlaceholder.text(app.lang), input)
            .id(GOTO_ID)
            .on_input(Message::GotoInput)
            .on_submit(Message::GotoSubmit),
    );
    bar_strip(
        &paint,
        None,
        row![
            text(Key::GoToLine.text(app.lang).trim_end_matches('…').to_string(), TextStyle::CALL),
            container(field).width(180),
            text(format!("{line} / {total}"), TextStyle::NUM).color(paint.fg_3()),
            Space::new().width(Fill),
            compact_button(&paint, Key::Cancel.text(app.lang), Tone::Neutral, Some(Message::Escape)),
        ]
        .spacing(SP2)
        .align_y(Alignment::Center),
    )
}

pub(super) fn info_view(app: &App) -> Option<bool> {
    let doc = app.doc().filter(|doc| doc.changed_on_disk)?;
    Some(doc.path.as_deref().is_some_and(|path| !path.exists()))
}

pub(super) fn infobar(app: &App, gone: bool) -> Element<'_, Message> {
    let paint = app.paint;
    let message = if gone { Key::DeletedOnDisk } else { Key::ChangedOnDisk };
    let mut actions = Vec::new();
    if !gone {
        actions.push(compact_button(&paint, Key::Reload.text(app.lang), Tone::Neutral, Some(Message::Disk(true))));
    }
    actions.push(compact_button(&paint, Key::KeepMine.text(app.lang), Tone::Ghost, Some(Message::Disk(false))));
    let warn = Some(glide_sdk::widget::Severity::Warn);
    glide_sdk::widget::info_bar(&paint, warn, message.text(app.lang), "", actions)
}
