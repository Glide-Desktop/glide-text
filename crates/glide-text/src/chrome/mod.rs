mod bars;
mod editing;
mod header;
mod menus;
mod overlays;
mod settings;
mod sidebar;
mod status;
#[cfg(test)]
mod tests;

use glide_sdk::anim::{grow, grow_x};
use glide_sdk::theme::R3;
use glide_sdk::widget::{pane, separator as rule, vertical_separator as vertical_rule};
use glide_sdk::window::resize_handles;
use iced::border::Radius;
use iced::widget::{column, row};
use iced::{Element, Fill};

use crate::app::{App, Message};
use bars::{find_bar, goto_bar, info_view, infobar};
use editing::editor;
use header::header;
use overlays::{dialog, finder_layer, menu_layer, notice};
use sidebar::sidebar;
use status::{status_bar, status_islands};

pub(crate) use bars::{FindView, find_view};
pub use header::{bar_x, compact};
pub(crate) use menus::export_menu;
pub use menus::{menu_actions, menu_items};

pub const HEADER: f32 = 38.0;
pub const STATUS: f32 = 26.0;
pub(crate) const ISLAND: f32 = 17.0;
pub(crate) const ISLAND_LIFT: f32 = glide_sdk::widget::ISLAND_GAP + ISLAND + 1.0;
pub(crate) const ISLAND_ZONE: f32 = ISLAND_LIFT + 14.0;
pub(crate) const SIDEBAR: f32 = 248.0;
pub(crate) const SIDEBAR_MIN_WINDOW: f32 = 560.0;
const MENU_WIDTH: f32 = 300.0;

pub fn view(app: &App) -> Element<'_, Message> {
    let paint = app.paint;
    let mut main = column![];
    if let Some((find, open)) = app.find_hold.show(find_view(app).as_ref()) {
        main = main.push(grow(open, column![find_bar(app, &find), rule(&paint)]));
    }
    if let Some((input, open)) = app.goto_hold.show(app.goto.as_ref()) {
        main = main.push(grow(open, column![goto_bar(app, &input), rule(&paint)]));
    }
    if let Some((gone, open)) = app.info_hold.show(info_view(app).as_ref()) {
        main = main.push(grow(open, column![infobar(app, gone), rule(&paint)]));
    }
    main = main.push(editor(app));
    let bottom_right = if app.edge_to_edge() || app.status_visible() { 0.0 } else { R3 };
    let bottom_left = if app.sidebar_visible() { 0.0 } else { bottom_right };
    let main = pane(paint.view_bg(), Radius::default().bottom_right(bottom_right).bottom_left(bottom_left), main);
    let main: Element<'_, Message> =
        if app.status_floating() { iced::widget::stack![main, status_islands(app)].into() } else { main.into() };
    let side = row![sidebar(app), vertical_rule(&paint)];
    let middle = row![grow_x(app.sidebar_visible(), side), main];
    let body = column![
        header(app),
        rule(&paint),
        middle.height(Fill),
        grow(app.status_visible(), column![rule(&paint), status_bar(app)])
    ];
    let body = glide_sdk::pointer::watched(app.pointer.clone(), body, app.status_zone(), Message::Pointer);
    let mut layers: Vec<Element<'_, Message>> = vec![body];
    if !app.edge_to_edge() {
        layers.push(resize_handles(Message::Window));
    }
    if let Some((text, at)) = &app.notice {
        layers.push(notice(app, text, *at));
    }
    if let Some(menu) = &app.menu {
        layers.push(menu_layer(app, menu));
    }
    if let Some(finder) = &app.finder {
        layers.push(finder_layer(app, finder));
    }
    if let Some(dialog) = app.dialog.as_ref().or(app.closing.as_ref()) {
        layers.push(self::dialog(app, dialog));
    }
    iced::widget::stack(layers).into()
}
