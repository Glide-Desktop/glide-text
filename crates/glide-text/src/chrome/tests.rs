use super::menus::{bar_items, opens_more};
use super::{bar_x, compact, export_menu, menu_actions, menu_items};
use crate::app::{App, Bar, Item, MenuKind};
use crate::syntax::Language;

#[test]
fn every_enabled_menu_row_is_reachable_from_the_keyboard() {
    let (app, _) = App::launch(None, &[]);
    for bar in Bar::ALL {
        let items = bar_items(&app, bar);
        let enabled = items.iter().filter(|item| matches!(item, Item::Action { enabled: true, .. })).count();
        assert_eq!(menu_actions(&app, &MenuKind::Bar(bar)).len(), enabled);
        assert!(enabled > 0, "{bar:?} has nothing to do");
    }
    let compact = menu_items(&app, &MenuKind::Compact);
    assert_eq!(compact.iter().filter(|item| matches!(item, Item::Heading(_))).count(), Bar::ALL.len());
}

#[test]
fn the_menu_bar_collapses_on_narrow_windows() {
    let (mut app, _) = App::launch(None, &[]);
    app.window.size = iced::Size::new(1200.0, 700.0);
    assert!(!compact(&app));
    assert!(bar_x(&app, Bar::Edit) > bar_x(&app, Bar::File));
    app.window.size = iced::Size::new(420.0, 400.0);
    assert!(compact(&app));
    assert_eq!(bar_x(&app, Bar::Help), bar_x(&app, Bar::File));
}

#[test]
fn the_exported_menu_bar_mirrors_the_window_menus_with_real_submenus() {
    use glide_app::menubar::Entry;
    fn walk<'a>(entries: &'a [Entry], actions: &mut usize, syntax: &mut Option<&'a [Entry]>) {
        for entry in entries {
            match entry {
                Entry::Action { id, .. } => {
                    *actions += 1;
                    assert_eq!(usize::try_from(*id).unwrap(), *actions, "ids follow the command table");
                }
                Entry::Submenu { children, .. } => {
                    if children.len() > Language::ALL.len() {
                        *syntax = Some(children);
                    }
                    walk(children, actions, syntax);
                }
                Entry::Separator => {}
            }
        }
    }
    let (app, _) = App::launch(None, &[]);
    let (menu, commands) = export_menu(&app);
    assert_eq!(menu.len(), Bar::ALL.len());
    let mut actions = 0;
    let mut syntax = None;
    walk(&menu, &mut actions, &mut syntax);
    assert_eq!(actions, commands.len());
    assert!(syntax.is_some(), "the highlight mode list is a submenu, not an in-window popup");
    assert!(!commands.iter().any(|command| opens_more(*command)), "commands that open popups are expanded");
}
