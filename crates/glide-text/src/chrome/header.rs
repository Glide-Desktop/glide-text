use glide_sdk::Paint;
use glide_sdk::theme::{SP1, SP2, component};
use glide_sdk::widget::{Icon, icon_button};
use iced::widget::{Space, row};
use iced::{Alignment, Element};

use super::HEADER;
use crate::app::{App, Bar, Command, MenuKind, Message};
use crate::i18n::Key;

const CONTROL: f32 = component::SMALL_CONTROL;
const TAB_WIDEST: f32 = 220.0;
const TAB_GRIP: f32 = 28.0;

fn bar_width(app: &App, bar: Bar) -> f32 {
    glide_sdk::menu::bar_width(bar.key().text(app.lang))
}

fn bar_start() -> f32 {
    SP2 + CONTROL + SP2
}

fn controls_width() -> f32 {
    3.0 * CONTROL + 2.0 * SP2 + SP2 + 2.0
}

#[must_use]
pub fn compact(app: &App) -> bool {
    let bars: f32 = Bar::ALL.iter().map(|bar| bar_width(app, *bar)).sum::<f32>() + SP1 * 5.0;
    bar_start() + bars + controls_width() + 120.0 > app.window.size.width
}

#[must_use]
pub fn bar_x(app: &App, target: Bar) -> f32 {
    if compact(app) {
        return bar_start();
    }
    let mut x = bar_start();
    for bar in Bar::ALL {
        if bar == target {
            break;
        }
        x += bar_width(app, bar) + SP1;
    }
    x
}

fn menu_bar(app: &App, paint: &Paint) -> Element<'static, Message> {
    let labels = Bar::ALL.map(|bar| bar.key().text(app.lang));
    let open = app.menu.as_ref().filter(|menu| menu.reveal.is_open()).and_then(|menu| match menu.kind {
        MenuKind::Bar(bar) => Bar::ALL.iter().position(|candidate| *candidate == bar),
        _ => None,
    });
    glide_sdk::menu::bar_of(paint, &labels, open).map(|event| match event {
        glide_sdk::menu::BarEvent::Pressed(index) => Message::BarPressed(Bar::ALL[index]),
        glide_sdk::menu::BarEvent::Hovered(index) => Message::BarHovered(Bar::ALL[index]),
    })
}

pub(super) fn header(app: &App) -> Element<'_, Message> {
    let paint = app.paint;
    let control_paint = app.window.controls_paint(&paint);
    let tabbed = app.docs.len() > 1 && !app.focus;
    let title = if app.shell_menu || tabbed {
        String::new()
    } else {
        app.doc().map_or_else(
            || Key::AppName.text(app.lang).to_string(),
            |doc| format!("{}{}", if doc.dirty() { "• " } else { "" }, app.doc_name(doc)),
        )
    };
    let mut header = glide_sdk::window::Header::new(title)
        .subtitle(app.subtitle())
        .labels(Key::Maximize.text(app.lang), Key::CloseWindow.text(app.lang))
        .height(HEADER);
    let mut taken = 0.0;
    if !app.shell_menu {
        header = header.leading(if compact(app) {
            let open = app.menu.as_ref().is_some_and(|menu| menu.kind == MenuKind::Compact && menu.reveal.is_open());
            icon_button(
                &control_paint,
                Icon::Menu,
                Key::Menu.text(app.lang),
                Some(Message::BarPressed(Bar::File)),
                open,
            )
        } else {
            taken = Bar::ALL.iter().map(|bar| bar_width(app, *bar) + SP1).sum::<f32>() - CONTROL - SP2;
            menu_bar(app, &control_paint)
        });
    }
    if tabbed {
        header = header.center(tab_bar(app, &control_paint));
    }
    let sidebar = Some(Message::Command(Command::ToggleSidebar));
    header = header
        .trailing(icon_button(&control_paint, Icon::Sidebar, Key::Sidebar.text(app.lang), sidebar, app.prefs.sidebar))
        .trailing(icon_button(
            &control_paint,
            Icon::Plus,
            Key::New.text(app.lang),
            Some(Message::Command(Command::New)),
            false,
        ));
    glide_sdk::window::header(&paint, &app.window, header, Message::Window, Message::CloseRequested, taken)
}

fn tab_room(app: &App) -> f32 {
    let menu = if app.shell_menu {
        0.0
    } else if compact(app) {
        CONTROL + SP2
    } else {
        Bar::ALL.iter().map(|bar| bar_width(app, *bar) + SP1).sum::<f32>()
    };
    app.window.size.width - bar_start() - menu - controls_width() - 2.0 * SP2 - TAB_GRIP
}

fn tab_bar<'a>(app: &'a App, control_paint: &Paint) -> Element<'a, Message> {
    use glide_sdk::widget::{Mark, Tab, tab_strip, tabs_fit};
    let tabs = app
        .docs
        .iter()
        .map(|doc| Tab::new(doc.id, app.tab_label(doc)).mark(if doc.dirty() { Mark::Dot } else { Mark::None }))
        .collect();
    let ground = if app.window.focused { app.paint.bar_bg() } else { app.paint.bar_bg_idle() };
    let strip: Element<'a, Message> = tab_strip(&app.paint, tabs, app.active)
        .height(HEADER)
        .widest(TAB_WIDEST)
        .ground(ground)
        .bare()
        .on_select(Message::TabPressed)
        .hovered(app.hovered_tab, Message::TabHovered)
        .on_reorder(Message::TabMoved)
        .on_menu(Message::TabMenu)
        .on_close(|index| Message::Command(Command::CloseTab(index)), Key::CloseTab.text(app.lang))
        .into();
    let mut bar = row![strip].align_y(Alignment::Center);
    if !tabs_fit(tab_room(app), app.docs.len()) {
        let listing = app.finder.as_ref().is_some_and(|finder| finder.mode == crate::finder::Mode::Tabs);
        let list = Some(Message::Command(Command::Tabs));
        bar = bar.push(icon_button(control_paint, Icon::Down, Key::AllTabs.text(app.lang), list, listing));
    }
    bar.push(Space::new().width(TAB_GRIP)).into()
}
