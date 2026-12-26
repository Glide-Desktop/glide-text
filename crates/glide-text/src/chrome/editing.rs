use std::cell::RefCell;
use std::collections::HashMap;

use glide_sdk::Paint;
use glide_sdk::theme::{SP3, SP4, SP5, SP6, TextStyle};
use glide_sdk::widget::{
    Icon, code_block, empty_note, empty_state, markdown_settings, markdown_view, scrollable, text,
    vertical_separator as vertical_rule,
};
use iced::widget::{Space, column, container, markdown, mouse_area, row};
use iced::{Element, Fill, Length, Padding};

use crate::app::{App, Command, EDITOR, Message};
use crate::i18n::Key;
use crate::syntax::{Bridge, Highlight, Language};
use crate::table::Table;

pub(super) struct Preview {
    pub(super) paint: Paint,
}

fn fenced(language: Language, code: &str) -> std::sync::Arc<crate::syntax::Lines> {
    thread_local! {
        static CACHE: RefCell<HashMap<(Language, String), std::sync::Arc<crate::syntax::Lines>>> =
            RefCell::new(HashMap::new());
    }
    let key = (language, code.to_string());
    if let Some(lines) = CACHE.with_borrow(|cache| cache.get(&key).cloned()) {
        return lines;
    }
    let lines = std::sync::Arc::new(crate::syntax::highlight(language, code));
    CACHE.with_borrow_mut(|cache| {
        if cache.len() > 64 {
            cache.clear();
        }
        cache.insert(key, std::sync::Arc::clone(&lines));
    });
    lines
}

impl<'a> markdown::Viewer<'a, Message> for Preview {
    fn on_link_click(url: markdown::Uri) -> Message {
        Message::Link(url)
    }

    fn code_block(
        &self, settings: markdown::Settings, language: Option<&'a str>, code: &'a str, _lines: &'a [markdown::Text],
    ) -> Element<'a, Message> {
        let paint = self.paint;
        let language = language.and_then(Language::from_key).unwrap_or(Language::Plain);
        let palette = crate::syntax::Palette::new(&paint.tokens, crate::MONO);
        let lines = fenced(language, code.trim_end_matches('\n'));
        let rows = code.trim_end_matches('\n').split('\n').enumerate().map(|(index, line)| {
            let mut spans: Vec<iced::widget::text::Span<'a, (), iced::Font>> = Vec::new();
            let mut at = 0;
            for (range, style) in lines.get(index).map(Vec::as_slice).unwrap_or_default() {
                if range.start < at || range.end > line.len() {
                    continue;
                }
                if range.start > at {
                    spans.push(iced::widget::span(&line[at..range.start]).font(crate::MONO));
                }
                let highlight = palette.format(*style);
                spans.push(
                    iced::widget::span(&line[range.clone()])
                        .font(highlight.font.unwrap_or(crate::MONO))
                        .color_maybe(highlight.color),
                );
                at = range.end;
            }
            if at < line.len() || line.is_empty() {
                spans.push(iced::widget::span(&line[at..]).font(crate::MONO));
            }
            iced::widget::rich_text(spans).size(settings.code_size).into()
        });
        code_block(&paint, iced::widget::column(rows), settings.code_size.0)
    }
}

fn table_view<'a>(app: &'a App, table: &'a Table) -> Element<'a, Message> {
    use glide_sdk::widget::{TABLE_CELL, TABLE_ROW, table_header, table_row};
    let paint = app.paint;
    let Some((head, body)) = table.rows.split_first() else {
        return empty_note(&paint, Icon::File, "", Key::EmptyTable.text(app.lang));
    };
    let widths = &table.widths;
    let cells = |values: &'a [String], bold: bool, color: iced::Color| -> Vec<Element<'a, Message>> {
        let style = if bold { TextStyle { weight: 600, ..TextStyle::CAP } } else { TextStyle::CAP };
        (0..widths.len())
            .map(|column| {
                let value = values.get(column).map_or("", String::as_str);
                container(text(value, style).color(color).wrapping(glide_sdk::widget::Wrapping::None))
                    .width(Length::FillPortion(widths[column]))
                    .padding(Padding::from([0.0, TABLE_CELL]))
                    .clip(true)
                    .into()
            })
            .collect()
    };
    let header = table_header(&paint, cells(head, true, paint.fg_2()));
    let shown = crate::table::shown(body.len(), app.table_offset, app.window.size.height, TABLE_ROW);
    let above = Space::new().height(shown.start as f32 * TABLE_ROW);
    let below = Space::new().height((body.len() - shown.end) as f32 * TABLE_ROW);
    let lines = body.iter().enumerate().take(shown.end).skip(shown.start).map(|(index, values)| {
        let content = iced::widget::Row::with_children(cells(values, false, paint.fg_1()));
        table_row(&paint, content, 0.0, index % 2 == 1, 0.0, TABLE_ROW)
    });
    let body = scrollable(&paint, column![above, iced::widget::column(lines), below])
        .on_scroll(|view| Message::TableScrolled(view.absolute_offset().y));
    column![header, body.height(Fill)].into()
}

pub(super) fn editor(app: &App) -> Element<'_, Message> {
    let paint = app.paint;
    let Some(doc) = app.doc() else {
        return empty_state(&paint, Icon::File, Key::EmptyTitle.text(app.lang), Key::EmptyBody.text(app.lang), None);
    };
    let blocked = app.dialog.is_some() || app.menu_open() || app.finder.is_some();
    let editor = glide_sdk::widget::editor(&paint, &doc.content)
        .id(EDITOR)
        .on_action(Message::Edit)
        .key_binding(move |press| if blocked { None } else { crate::app::binding(press) })
        .font(app.font())
        .size(app.font_size())
        .padding(Padding { top: SP3, bottom: SP6, left: SP5, right: SP4 })
        .highlight_with::<Bridge>(app.settings(doc), Highlight::to_format);
    let editor = glide_sdk::widget::scrolled_editor(&paint, editor, |lines| {
        Message::Edit(iced::widget::text_editor::Action::Scroll { lines })
    });
    let editor = mouse_area(editor).on_right_press(Message::Command(Command::ContextMenu));
    if !app.previewing() {
        if app.focus {
            let width = app.font_size() * 0.62 * 72.0 + SP5 + SP4;
            return container(container(editor).width(Fill).max_width(width)).width(Fill).center_x(Fill).into();
        }
        return editor.into();
    }
    if let Some(table) = &app.table {
        return row![
            container(editor).width(Fill),
            vertical_rule(&paint),
            container(table_view(app, table)).width(Fill)
        ]
        .into();
    }
    let items = app.markdown.as_ref().map(|(_, _, items)| items.as_slice()).unwrap_or_default();
    let settings = markdown_settings(&paint, app.font_size(), crate::MONO);
    let viewer = Preview { paint };
    let preview = markdown_view(&paint, items, settings, &viewer);
    row![
        container(editor).width(Fill),
        vertical_rule(&paint),
        container(glide_sdk::widget::arriving(preview)).width(Fill)
    ]
    .into()
}
