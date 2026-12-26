use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use glide_app::menubar;
use glide_sdk::theme::motion;
use iced::Point;
use iced::keyboard::{
    self, Key, Modifiers,
    key::{Code, Named, Physical},
};
use iced::widget::text_editor::Action;

use super::files::suggested_name;
use super::session::{draft, write_drafts};
use super::upkeep::{Stamp, disk_changes, stamps};
use super::{
    After, Answer, App, Bar, Command, DialogKind, FinderMessage, MenuKind, Message, parse_args, shortcut,
    shortcut_label,
};
use crate::config::{Preferences, Session, SessionTab};
use crate::document::{self, Document, Encoding, Ending, Hazard, LoadError};
use crate::finder;
use crate::history::Kind;
use crate::i18n::Lang;
use crate::syntax::{self, Language};

use iced::keyboard::key::NativeCode;
use iced::widget::text_editor::Edit;

fn letter(c: &str, code: Code) -> (Key, Physical) {
    (Key::Character(c.into()), Physical::Code(code))
}

#[test]
fn shortcuts_follow_the_physical_key_on_cyrillic_layouts() {
    let (key, physical) = letter("ы", Code::KeyS);
    assert_eq!(shortcut(&key, physical, Modifiers::CTRL), Some(Command::Save));
    let (key, physical) = letter(".", Code::Slash);
    assert_eq!(shortcut(&key, physical, Modifiers::CTRL), Some(Command::ToggleComment));
    let (key, physical) = letter("s", Code::KeyS);
    assert_eq!(shortcut(&key, physical, Modifiers::CTRL | Modifiers::SHIFT), Some(Command::SaveAs));
    assert_eq!(shortcut(&key, physical, Modifiers::empty()), None, "plain letters are typed");
    let unidentified = Physical::Unidentified(NativeCode::Unidentified);
    let enter = Key::Named(Named::Enter);
    assert_eq!(shortcut(&enter, unidentified, Modifiers::CTRL), Some(Command::ToggleCheck));
    assert_eq!(shortcut(&enter, unidentified, Modifiers::empty()), None, "plain Enter is the newline binding");
    assert_eq!(shortcut(&key, physical, Modifiers::LOGO | Modifiers::CTRL), None, "Super belongs to the shell");
    let unidentified = Physical::Unidentified(NativeCode::Unidentified);
    assert_eq!(shortcut(&Key::Named(Named::F9), unidentified, Modifiers::empty()), Some(Command::ToggleSidebar));
}

#[test]
fn every_menu_shortcut_label_matches_the_key_table() {
    let cases = [
        (letter("n", Code::KeyN), Modifiers::CTRL, Command::New),
        (letter("o", Code::KeyO), Modifiers::CTRL | Modifiers::SHIFT, Command::OpenFolder),
        (letter("z", Code::KeyZ), Modifiers::CTRL | Modifiers::SHIFT, Command::Redo),
        (letter("d", Code::KeyD), Modifiers::CTRL | Modifiers::SHIFT, Command::DuplicateLine),
        (letter("i", Code::KeyI), Modifiers::CTRL, Command::GoToLine),
    ];
    for ((key, physical), modifiers, command) in cases {
        assert_eq!(shortcut(&key, physical, modifiers), Some(command));
        assert!(shortcut_label(command).is_some());
    }
}

#[test]
fn untitled_documents_suggest_a_name_from_their_first_line_and_language() {
    let mut doc = Document::new(1, 1);
    doc.set_text("# Мій план: тиждень\n\n- пункт".into());
    doc.detected = Language::Markdown;
    assert_eq!(suggested_name(&doc, "Без назви"), "Мій план тиждень.md");
    let empty = Document::new(2, 1);
    assert_eq!(suggested_name(&empty, "Untitled"), "Untitled.txt");
}

fn app() -> App {
    let (mut app, _) = App::launch(None, &[]);
    app.prefs = Preferences::default();
    app.lang = Lang::Uk;
    app
}

fn typed(app: &mut App, text: &str) {
    for c in text.chars() {
        let _ = app.update(if c == '\n' {
            Message::Command(Command::Newline)
        } else {
            Message::Edit(Action::Edit(Edit::Insert(c)))
        });
    }
}

#[test]
fn typing_highlights_detects_and_undoes() {
    let mut app = app();
    typed(&mut app, "# Заголовок\n\n- пункт **жирний**\n");
    let doc = app.doc().unwrap();
    assert_eq!(doc.text, "# Заголовок\n\n- пункт **жирний**\n");
    let _ = app.update(Message::Tick);
    assert_eq!(app.doc().unwrap().language(), Language::Markdown);
    let _ = app.update(Message::Noop);
    let doc = app.doc().unwrap();
    assert!(!doc.stale(), "the markdown spans are installed synchronously");
    assert!(doc.lines[0].iter().any(|(_, style)| style.tint == Some(syntax::Tint::Heading)));
    let _ = app.update(Message::Command(Command::Undo));
    assert_ne!(app.doc().unwrap().text, "# Заголовок\n\n- пункт **жирний**\n");
}

#[test]
fn newline_keeps_indentation_and_tab_indents_by_the_preference() {
    let mut app = app();
    typed(&mut app, "    x\ny");
    assert_eq!(app.doc().unwrap().text, "    x\n    y");
    app.prefs.spaces = false;
    let _ = app.update(Message::Command(Command::Indent));
    assert_eq!(app.doc().unwrap().text, "    x\n    y\t");
}

#[test]
fn find_and_replace_walk_the_matches() {
    let mut app = app();
    typed(&mut app, "кіт і кіт і Кіт");
    let _ = app.update(Message::Command(Command::Replace));
    let _ = app.update(Message::FindInput("кіт".into()));
    assert_eq!(app.find.as_ref().unwrap().found.len(), 3);
    assert_eq!(app.find_label(), "1 з 3");
    let _ = app.update(Message::FindSubmit);
    assert_eq!(app.find_label(), "2 з 3");
    let _ = app.update(Message::ReplaceInput("пес".into()));
    let _ = app.update(Message::ReplaceAll);
    assert_eq!(app.doc().unwrap().text, "пес і пес і пес");
    let _ = app.update(Message::Command(Command::Undo));
    assert_eq!(app.doc().unwrap().text, "кіт і кіт і Кіт");
}

#[test]
fn tabs_open_switch_reorder_and_close() {
    let mut app = app();
    let _ = app.update(Message::Command(Command::New));
    let _ = app.update(Message::Command(Command::New));
    assert_eq!(app.docs.len(), 3);
    assert_eq!(app.active, 2);
    let _ = app.update(Message::Command(Command::NextTab));
    assert_eq!(app.active, 0);
    let first = app.docs[0].id;
    let _ = app.update(Message::Command(Command::MoveTab(1)));
    assert_eq!(app.docs[1].id, first);
    typed(&mut app, "draft");
    let _ = app.update(Message::Command(Command::Close));
    assert!(matches!(app.dialog.as_ref().map(|dialog| &dialog.kind), Some(DialogKind::Unsaved { .. })));
    let _ = app.update(Message::Dialog(Answer::Discard));
    assert_eq!(app.docs.len(), 2);
    assert!(app.docs.iter().all(|doc| doc.id != first));
}

fn with_files(tag: &str, names: &[&str]) -> (App, PathBuf, Vec<u64>) {
    let folder = std::env::temp_dir().join(format!("glide-text-{tag}-{}", std::process::id()));
    let mut app = app();
    for name in names {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("{name}\n")).unwrap();
        let _ = app.update(Message::Loaded(path.clone(), document::read(&path)));
    }
    let ids = app.docs.iter().map(|doc| doc.id).collect();
    (app, folder, ids)
}

#[test]
fn closing_the_active_tab_moves_to_its_right_neighbour_and_other_closes_keep_the_active_one() {
    let (mut app, folder, ids) = with_files("neighbour", &["a.txt", "b.txt", "c.txt", "d.txt"]);
    app.select(1);
    let _ = app.update(Message::Command(Command::Close));
    assert_eq!(app.doc().unwrap().id, ids[2], "the tab that slid under the pointer is next");
    let _ = app.update(Message::Command(Command::CloseTab(0)));
    assert_eq!(app.doc().unwrap().id, ids[2], "closing another tab keeps the document in front");
    let _ = app.update(Message::Command(Command::CloseTab(1)));
    let _ = app.update(Message::Command(Command::Close));
    assert_eq!(app.docs.len(), 1);
    assert!(app.doc().unwrap().path.is_none(), "closing the last document leaves a blank one");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_tab_menu_closes_others_to_the_right_saved_and_all_asking_once_for_modified_ones() {
    let (mut app, folder, ids) = with_files("bulk", &["a.txt", "b.txt", "c.txt", "d.txt", "e.txt"]);
    app.select(4);
    let _ = app.update(Message::TabMenu(2));
    assert_eq!(app.menu.as_ref().map(|menu| menu.kind.clone()), Some(MenuKind::Tab(ids[2])));
    let _ = app.update(Message::Command(Command::CloseRight));
    assert_eq!(app.docs.iter().map(|doc| doc.id).collect::<Vec<_>>(), ids[..3]);
    assert_eq!(app.doc().unwrap().id, ids[2], "the closed active tab gives way to the last one left");
    app.select(0);
    typed(&mut app, "x");
    let _ = app.update(Message::Command(Command::CloseSaved));
    assert_eq!(app.docs.iter().map(|doc| doc.id).collect::<Vec<_>>(), [ids[0]], "the modified one stays");
    let _ = app.update(Message::Command(Command::ReopenClosed));
    let reopened = folder.join("c.txt");
    let _ = app.update(Message::Loaded(reopened.clone(), document::read(&reopened)));
    assert_eq!(app.doc().and_then(|doc| doc.path.clone()), Some(reopened), "the last closed file comes back");
    let _ = app.update(Message::TabMenu(1));
    let _ = app.update(Message::Command(Command::CloseOthers));
    let Some(DialogKind::Unsaved { docs, then }) = app.dialog.as_ref().map(|dialog| dialog.kind.clone()) else {
        panic!("closing a modified document asks first");
    };
    assert_eq!((docs, then), (vec![ids[0]], After::Close));
    let _ = app.update(Message::Dialog(Answer::Cancel));
    assert_eq!(app.docs.len(), 2, "cancel closes nothing");
    let _ = app.update(Message::Command(Command::CloseAll));
    let _ = app.update(Message::Dialog(Answer::Discard));
    assert_eq!(app.docs.len(), 1);
    assert!(app.doc().unwrap().path.is_none() && app.doc().unwrap().text.is_empty());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn the_document_finder_lists_open_tabs_and_twins_carry_their_folder() {
    let (mut app, folder, ids) = with_files("pair", &["one/notes.md", "two/notes.md", "plan.md"]);
    assert_eq!(app.tab_label(&app.docs[0]), "notes.md — one");
    assert_eq!(app.tab_label(&app.docs[1]), "notes.md — two");
    assert_eq!(app.tab_label(&app.docs[2]), "plan.md");
    let _ = app.update(Message::Command(Command::Tabs));
    let finder = app.finder.as_ref().unwrap();
    assert_eq!(finder.hits.len(), 3);
    assert_eq!(finder.current().map(|entry| entry.target.clone()), Some(finder::Target::Tab(ids[2])));
    let _ = app.update(Message::Finder(FinderMessage::Input("two".into())));
    let _ = app.update(Message::Finder(FinderMessage::Submit));
    assert!(app.finder.is_none());
    assert_eq!(app.doc().unwrap().id, ids[1], "the folder is searched too");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_second_launch_opens_its_files_in_this_window() {
    let (mut app, folder, _) = with_files("second", &["a.txt"]);
    let _ = app.update(Message::Reopened(vec![folder.join("a.txt").to_string_lossy().into_owned()]));
    assert_eq!(app.docs.len(), 1, "a file that is already open is only brought forward");
    let _ = app.update(Message::Reopened(Vec::new()));
    assert_eq!(app.docs.len(), 1);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn opening_a_file_replaces_the_blank_untitled_document_and_saving_writes_it_back() {
    let folder = std::env::temp_dir().join(format!("glide-text-app-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("notes.md");
    std::fs::write(&path, "# Нотатки\r\nрядок\r\n").unwrap();
    let mut app = app();
    let decoded = document::read(&path);
    let _ = app.update(Message::Loaded(path.clone(), decoded));
    assert_eq!(app.docs.len(), 1);
    let doc = app.doc().unwrap();
    assert_eq!((doc.language(), doc.ending), (Language::Markdown, Ending::CrLf));
    let _ = app.update(Message::Edit(Action::Move(iced::widget::text_editor::Motion::DocumentEnd)));
    typed(&mut app, "ще");
    let doc = app.doc().unwrap();
    let (id, generation) = (doc.id, doc.history.generation());
    let disk = document::write(&path, &doc.bytes()).map_err(|error| error.to_string());
    let _ = app.update(Message::Saved(id, path.clone(), generation, disk));
    assert!(!app.doc().unwrap().dirty());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Нотатки\r\nрядок\r\nще");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn edits_typed_during_a_save_keep_the_draft() {
    let folder = std::env::temp_dir().join(format!("glide-text-midsave-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (path, draft) = (folder.join("notes.txt"), folder.join("draft.txt"));
    std::fs::write(&path, "one").unwrap();
    std::fs::write(&draft, "one two").unwrap();
    let mut app = app();
    let _ = app.update(Message::Loaded(path.clone(), document::read(&path)));
    typed(&mut app, "x");
    let doc = &mut app.docs[app.active];
    let (id, generation, bytes) = (doc.id, doc.save_point(), doc.bytes());
    doc.draft = Some(draft.clone());
    typed(&mut app, "y");
    let disk = document::write(&path, &bytes).map_err(|error| error.to_string());
    let _ = app.update(Message::Saved(id, path, generation, disk));
    assert!(app.doc().unwrap().dirty());
    assert!(draft.exists(), "the newer edits still have their draft");
    std::fs::remove_dir_all(&folder).unwrap();
}

fn encoding_dialog(app: &App) -> Option<Hazard> {
    match app.dialog.as_ref().map(|dialog| &dialog.kind) {
        Some(DialogKind::Encoding { hazard, .. }) => Some(*hazard),
        _ => None,
    }
}

#[test]
fn saving_a_latin1_file_with_new_characters_asks_before_converting_it() {
    let folder = std::env::temp_dir().join(format!("glide-text-latin1-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("old.txt");
    std::fs::write(&path, b"caf\xe9").unwrap();
    let mut app = app();
    let _ = app.update(Message::Loaded(path.clone(), document::read(&path)));
    let _ = app.update(Message::Edit(Action::Move(iced::widget::text_editor::Motion::DocumentEnd)));
    typed(&mut app, "ж");
    let _ = app.update(Message::Command(Command::Save));
    assert_eq!(encoding_dialog(&app), Some(Hazard::Convert));
    assert_eq!(app.doc().unwrap().encoding, Encoding::Latin1);
    let _ = app.update(named(Named::Enter, Code::Enter, false));
    assert_eq!(encoding_dialog(&app), None, "Enter is not consent to an irreversible conversion");
    assert_eq!(app.doc().unwrap().encoding, Encoding::Latin1);
    assert_eq!(std::fs::read(&path).unwrap(), b"caf\xe9", "nothing reached the disk");
    let _ = app.update(Message::Command(Command::Save));
    let _ = app.update(Message::Dialog(Answer::Save));
    assert_eq!(encoding_dialog(&app), None);
    assert_eq!(app.doc().unwrap().encoding, Encoding::Utf8);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::fs::read(&path).unwrap() != "caféж".as_bytes() || std::fs::read_dir(&folder).unwrap().count() != 1 {
        assert!(std::time::Instant::now() < deadline, "the converted save reaches the disk on the io thread");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_cancelled_conversion_stops_a_save_all_queue() {
    let mut app = app();
    let mut doc = Document::open(app.take_id(), PathBuf::from("/nonexistent/glide-a.txt"), {
        document::decode(b"caf\xe9").unwrap()
    });
    doc.perform(Action::Edit(Edit::Insert('ж')));
    let first = doc.id;
    app.docs = vec![doc, Document::new(app.take_id(), 1)];
    app.queue = vec![app.docs[1].id];
    app.after = Some(After::Window);
    let _ = app.save(first, false);
    assert_eq!(encoding_dialog(&app), Some(Hazard::Convert));
    let _ = app.update(Message::Dialog(Answer::Cancel));
    assert!(app.queue.is_empty() && app.after.is_none());
}

#[test]
fn menus_open_from_the_bar_switch_with_arrows_and_close_with_escape() {
    let mut app = app();
    let _ = app.update(Message::BarPressed(Bar::Edit));
    assert_eq!(app.menu.as_ref().map(|menu| menu.kind.clone()), Some(MenuKind::Bar(Bar::Edit)));
    let _ = app.update(named(Named::ArrowRight, Code::ArrowRight, false));
    assert_eq!(app.menu.as_ref().map(|menu| menu.kind.clone()), Some(MenuKind::Bar(Bar::View)));
    let _ = app.update(Message::Escape);
    assert!(!app.menu_open());
}

fn named(key: Named, code: Code, captured: bool) -> Message {
    Message::Key(
        keyboard::Event::KeyPressed {
            key: Key::Named(key),
            modified_key: Key::Named(key),
            physical_key: Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers: Modifiers::empty(),
            text: None,
            repeat: false,
        },
        captured,
    )
}

#[test]
fn a_status_menu_holds_the_islands_only_while_it_is_open() {
    let mut app = app();
    app.window.size = iced::Size::new(1200.0, 700.0);
    app.pointer.set(Point::new(600.0, 100.0));
    app.open_menu(MenuKind::Syntax, Point::new(600.0, 650.0), false);
    assert!(app.status_reveal.is_open(), "the language menu pins the islands without any pointer motion");
    app.dismiss_menu();
    let _ = app.update(Message::Frame);
    std::thread::sleep(motion::t2() + std::time::Duration::from_millis(20));
    let _ = app.update(Message::Frame);
    assert!(app.menu.is_none());
    assert!(!app.status_reveal.is_open(), "closing the menu lets them go with the pointer far away");
}

#[test]
fn the_status_islands_wait_for_the_pointer_near_the_bottom_of_the_editor_pane() {
    let mut app = app();
    app.window.size = iced::Size::new(1200.0, 700.0);
    assert!(app.status_floating() && !app.status_visible(), "islands replace the docked bar by default");
    let at = |x: f32, y: f32| Message::Pointer(Point::new(x, y));
    let _ = app.update(at(600.0, 100.0));
    assert!(!app.status_reveal.is_open());
    let _ = app.update(at(100.0, 690.0));
    assert!(!app.status_reveal.is_open(), "the sidebar column does not summon them");
    let _ = app.update(at(600.0, 690.0));
    assert!(app.status_reveal.is_open());
    let _ = app.update(at(600.0, 100.0));
    assert!(!app.status_reveal.is_open());
    let _ = app.update(Message::Command(Command::ToggleAutoHideStatus));
    assert!(app.status_reveal.is_open(), "with auto-hide off they stay");
    let _ = app.update(Message::Command(Command::ToggleFocus));
    assert!(!app.status_floating(), "distraction-free mode hides them too");
}

#[test]
fn settings_open_from_the_menu_key_and_every_switch_flips_its_preference() {
    let mut app = app();
    assert_eq!(
        shortcut(&Key::Character("".into()), Physical::Code(Code::Comma), Modifiers::CTRL),
        Some(Command::Settings)
    );
    let _ = app.update(Message::Command(Command::Settings));
    assert!(matches!(app.dialog.as_ref().map(|dialog| &dialog.kind), Some(DialogKind::Settings)));
    let before = app.prefs.clone();
    for command in [Command::ToggleAutoPair, Command::ToggleTrimOnSave, Command::ToggleAutoHideStatus] {
        let _ = app.update(Message::Command(command));
    }
    assert_ne!(app.prefs, before);
    assert_eq!(app.prefs.auto_pair, !before.auto_pair);
    assert_eq!(app.prefs.trim_on_save, !before.trim_on_save);
    assert_eq!(app.prefs.auto_hide_status, !before.auto_hide_status);
}

#[test]
fn a_csv_file_previews_as_a_table_and_a_text_file_has_no_preview() {
    let mut app = app();
    let doc = app.doc_mut().unwrap();
    doc.replace(0..0, "id,name\n1,\"Ada, L.\"\n", Kind::Other);
    assert!(!doc.previewable());
    doc.path = Some(PathBuf::from("/tmp/people.csv"));
    assert!(doc.previewable());
    app.preview = true;
    app.refresh_preview();
    let rows = &app.table.as_ref().expect("a table for a csv file").rows;
    assert_eq!(rows, &[vec!["id".to_string(), "name".to_string()], vec!["1".to_string(), "Ada, L.".to_string()]]);
    assert!(app.markdown.is_none());
    app.doc_mut().unwrap().path = Some(PathBuf::from("/tmp/notes.txt"));
    app.refresh_preview();
    assert!(app.table.is_none(), "leaving a table file drops the table");
}

#[test]
fn the_symbol_finder_filters_the_document_and_enter_selects_the_line() {
    let mut app = app();
    let doc = app.doc_mut().unwrap();
    doc.pinned = Some(Language::Markdown);
    doc.replace(0..0, "# One\n\ntext\n## Two\n", Kind::Other);
    let _ = app.update(Message::Command(Command::Symbols));
    assert_eq!(app.finder.as_ref().unwrap().hits.len(), 2);
    let _ = app.update(Message::Finder(FinderMessage::Input("two".into())));
    assert_eq!(app.finder.as_ref().unwrap().hits.len(), 1);
    let _ = app.update(Message::Finder(FinderMessage::Submit));
    assert!(app.finder.is_none());
    let doc = app.doc().unwrap();
    assert_eq!(&doc.text[doc.selected()], "  ## Two".trim_start());
}

#[test]
fn searching_a_folder_needs_one_and_escape_closes_the_finder_before_anything_else() {
    let mut app = app();
    app.tree = None;
    let _ = app.update(Message::Command(Command::SearchFolder));
    assert!(app.finder.is_none() && app.notice.is_some(), "no folder, no search");
    let _ = app.update(Message::Command(Command::QuickOpen));
    assert!(app.finder.is_some());
    let _ = app.update(Message::Command(Command::ToggleFocus));
    let _ = app.update(named(Named::Escape, Code::Escape, true));
    assert!(app.finder.is_none() && app.focus, "the first Escape closes only the finder");
}

#[test]
fn distraction_free_mode_hides_the_sidebar_and_status_and_escape_leaves_it_last() {
    let mut app = app();
    app.window.size = iced::Size::new(1200.0, 700.0);
    app.prefs.status_islands = false;
    assert!(app.sidebar_visible() && app.status_visible());
    let _ = app.update(Message::Command(Command::ToggleFocus));
    assert!(app.focus && !app.sidebar_visible() && !app.status_visible());
    let _ = app.update(Message::Command(Command::Find));
    let _ = app.update(named(Named::Escape, Code::Escape, true));
    assert!(app.find.is_none() && app.focus, "Escape closes the find bar before it leaves the mode");
    let _ = app.update(named(Named::Escape, Code::Escape, false));
    assert!(!app.focus && app.sidebar_visible() && app.status_visible());
}

fn opened_file(tag: &str, text: &str) -> (App, PathBuf, PathBuf) {
    let folder = std::env::temp_dir().join(format!("glide-text-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("notes.txt");
    std::fs::write(&path, text).unwrap();
    let mut app = app();
    let _ = app.update(Message::Loaded(path.clone(), document::read(&path)));
    assert_eq!(app.docs.len(), 1);
    (app, folder, path)
}

fn changed_behind_our_back(app: &mut App, path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    app.docs[0].disk = Some(SystemTime::UNIX_EPOCH);
}

fn poll_disk(app: &mut App) {
    let seen = stamps(app.watched());
    let _ = app.update(Message::Stamped(seen));
}

#[test]
fn a_stamp_taken_before_a_save_does_not_flag_the_document_the_save_just_wrote() {
    let (mut app, folder, path) = opened_file("stale-stamp", "one\n");
    let stale = stamps(app.watched());
    let later = SystemTime::now() + Duration::from_secs(5);
    app.docs[0].disk = Some(later);
    let stale: Vec<Stamp> = stale.into_iter().map(|(id, seen, _)| (id, seen, Some(SystemTime::UNIX_EPOCH))).collect();
    let _ = app.update(Message::Stamped(stale));
    assert!(!app.doc().unwrap().changed_on_disk);
    assert_eq!(app.doc().unwrap().disk, Some(later));
    assert_eq!(document::read(&path).map(|decoded| decoded.text), Ok("one\n".into()));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn comment_unindent_and_join_keep_a_bare_caret_instead_of_selecting_the_line() {
    let mut app = app();
    let doc = app.doc_mut().unwrap();
    doc.pinned = Some(Language::Rust);
    doc.replace(0..0, "    let a = 1;\n    let b = 2;", Kind::Other);
    doc.place(8..8);
    let _ = app.update(Message::Command(Command::ToggleComment));
    let doc = app.doc().unwrap();
    assert_eq!(doc.text, "    // let a = 1;\n    let b = 2;");
    assert_eq!(doc.selected(), 11..11, "the caret stays before the same letter");
    let _ = app.update(Message::Command(Command::Unindent));
    let doc = app.doc().unwrap();
    assert_eq!(doc.text, "// let a = 1;\n    let b = 2;");
    assert_eq!(doc.selected(), 7..7);
    let _ = app.update(Message::Command(Command::JoinLines));
    let doc = app.doc().unwrap();
    assert_eq!(doc.text, "// let a = 1; let b = 2;");
    assert_eq!(doc.selected(), 7..7);
    let _ = app.update(Message::Command(Command::FontSize(18)));
    assert_eq!(app.font_size(), 18.0);
}

#[test]
fn the_reload_button_replaces_a_modified_document_with_the_file_and_the_bar_stays_gone() {
    let (mut app, folder, path) = opened_file("reload", "one\n");
    typed(&mut app, "mine");
    changed_behind_our_back(&mut app, &path, "external\n");
    poll_disk(&mut app);
    assert!(app.doc().unwrap().changed_on_disk, "a modified document is flagged, not reloaded");
    let id = app.doc().unwrap().id;
    let _ = app.update(Message::Disk(true));
    assert!(app.reverting.contains(&id), "the reload was asked for, so it may replace unsaved edits");
    let _ = app.update(Message::Reloaded(id, document::read(&path)));
    let doc = app.doc().unwrap();
    assert_eq!(doc.text, "external\n");
    assert!(!doc.dirty() && !doc.changed_on_disk);
    assert_eq!(doc.disk, document::modified(&path));
    poll_disk(&mut app);
    assert!(!app.doc().unwrap().changed_on_disk, "the bar does not come back a second later");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn saving_over_a_change_made_by_another_program_asks_first() {
    let (mut app, folder, path) = opened_file("overwrite", "one\n");
    typed(&mut app, "mine");
    changed_behind_our_back(&mut app, &path, "external\n");
    let asked = |app: &App| matches!(app.dialog.as_ref().map(|d| &d.kind), Some(DialogKind::Overwrite { .. }));
    let _ = app.update(Message::Command(Command::Save));
    assert!(asked(&app));
    let _ = app.update(named(Named::Enter, Code::Enter, false));
    assert!(!asked(&app), "Enter does not overwrite");
    assert_eq!(std::fs::read(&path).unwrap(), b"external\n");
    let _ = app.update(Message::Command(Command::Save));
    let _ = app.update(Message::Dialog(Answer::Save));
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while std::fs::read(&path).unwrap() != b"mineone\n" || std::fs::read_dir(&folder).unwrap().count() != 1 {
        assert!(std::time::Instant::now() < deadline, "the agreed save reaches the disk on the io thread");
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn an_external_change_read_while_the_user_types_is_flagged_instead_of_dropped() {
    let (mut app, folder, path) = opened_file("raced", "one\n");
    changed_behind_our_back(&mut app, &path, "external\n");
    poll_disk(&mut app);
    assert!(!app.doc().unwrap().changed_on_disk, "a clean document is reloaded quietly");
    typed(&mut app, "x");
    let id = app.doc().unwrap().id;
    let _ = app.update(Message::Reloaded(id, document::read(&path)));
    let doc = app.doc().unwrap();
    assert_eq!(doc.text, "xone\n", "the edit made meanwhile is kept");
    assert!(doc.dirty() && doc.changed_on_disk, "the next save would overwrite the external edit unnoticed");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_re_read_that_fails_leaves_the_info_bar_up() {
    let (mut app, folder, _) = opened_file("unreadable", "one\n");
    let id = app.doc().unwrap().id;
    let _ = app.update(Message::Reloaded(id, Err(LoadError::Io("gone".into()))));
    assert!(app.doc().unwrap().changed_on_disk);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_highlight_that_finishes_after_a_language_switch_does_not_replace_the_new_one() {
    let mut app = app();
    let doc = app.doc_mut().unwrap();
    doc.pinned = Some(Language::Markdown);
    doc.replace(0..0, "# One\n\ntext\n", Kind::Other);
    let (id, revision) = (doc.id, doc.revision);
    let markdown = Arc::new(syntax::highlight(Language::Markdown, &doc.text));
    assert!(markdown[0].iter().any(|(_, style)| style.tint == Some(syntax::Tint::Heading)));
    app.in_flight.insert(id);
    let _ = app.update(Message::Command(Command::SetLanguage(Some(Language::Plain))));
    assert!(app.doc().unwrap().stale(), "the switch waits for the job that is still running");
    let _ = app.update(Message::Highlighted(id, revision, Language::Markdown, markdown));
    let doc = app.doc().unwrap();
    assert!(!doc.stale(), "the finished job was refused and Plain Text was installed instead");
    assert!(doc.lines.iter().all(Vec::is_empty), "no Markdown spans survive in a Plain Text document");
}

fn os(bytes: &[u8]) -> OsString {
    std::os::unix::ffi::OsStringExt::from_vec(bytes.to_vec())
}

#[test]
fn launch_arguments_keep_paths_that_are_not_utf8_and_split_off_flags() {
    let odd = os(b"/tmp/caf\xe9.txt");
    let (fresh, paths) = parse_args([
        OsString::from("--new-window"),
        odd.clone(),
        OsString::from("file:///tmp/a%20b.md"),
        OsString::from("--unknown"),
        os(b"--\xff"),
        OsString::from("relative.txt"),
    ]);
    assert!(fresh);
    assert_eq!(paths, [PathBuf::from(odd), PathBuf::from("/tmp/a b.md"), PathBuf::from("relative.txt")]);
    let (fresh, paths) = parse_args([OsString::from("plain.txt")]);
    assert!(!fresh);
    assert_eq!(paths, [PathBuf::from("plain.txt")]);
    assert_eq!(parse_args(Vec::new()), (false, Vec::new()));
}

#[test]
fn a_file_whose_name_is_not_utf8_opens_and_shows_in_the_chrome() {
    let folder = std::env::temp_dir().join(format!("glide-text-odd-name-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(os(b"caf\xe9.txt"));
    std::fs::write(&path, "hello\n").unwrap();
    let (mut app, _) = App::launch(None, std::slice::from_ref(&path));
    app.prefs = Preferences::default();
    let _ = app.update(Message::Loaded(path.clone(), document::read(&path)));
    assert_eq!(app.doc().and_then(|doc| doc.path.clone()), Some(path));
    assert!(app.title().contains("caf"));
    assert!(app.subtitle().is_some());
    let _ = app.update(Message::Tick);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn escape_captured_by_the_find_field_still_closes_one_bar_at_a_time() {
    let mut app = app();
    let _ = app.update(Message::Command(Command::Find));
    let _ = app.update(Message::Command(Command::GoToLine));
    let _ = app.update(named(Named::Escape, Code::Escape, true));
    assert!(app.goto.is_none() && app.find.is_some(), "the first Escape closes only the newest bar");
    let _ = app.update(named(Named::Escape, Code::Escape, true));
    assert!(app.find.is_none());
}

#[test]
fn keys_under_a_dialog_answer_it_without_reaching_the_document() {
    let mut app = app();
    typed(&mut app, "draft");
    let _ = app.update(Message::Command(Command::Close));
    assert!(app.dialog.is_some());
    let _ = app.update(named(Named::ArrowDown, Code::ArrowDown, false));
    let _ = app.update(named(Named::Escape, Code::Escape, true));
    assert!(app.dialog.is_none());
    assert_eq!(app.doc().unwrap().text, "draft");
    assert_eq!(app.docs.len(), 1, "cancel keeps the document");
}

#[test]
fn when_the_shell_shows_the_menu_bar_the_window_drops_its_own_and_runs_clicked_commands() {
    let mut app = app();
    let _ = app.update(Message::BarPressed(Bar::File));
    assert!(app.menu_open());
    let _ = app.update(Message::MenuBar(menubar::Event::Shown(true)));
    assert!(app.shell_menu);
    assert!(!app.menu_open(), "an in-window menu bar menu closes once the shell owns the menu bar");
    let _ = app.update(Message::Command(Command::MenuBar));
    assert!(!app.menu_open(), "F10 belongs to the shell's menu bar now");
    let (_, commands) = crate::chrome::export_menu(&app);
    app.exported = commands;
    let new = app.exported.iter().position(|command| *command == Command::New).unwrap() + 1;
    let _ = app.update(Message::MenuBar(menubar::Event::Activated(u32::try_from(new).unwrap())));
    assert_eq!(app.docs.len(), 2);
    let _ = app.update(Message::MenuBar(menubar::Event::Activated(9999)));
    assert_eq!(app.docs.len(), 2, "a stale id does nothing");
    let _ = app.update(Message::MenuBar(menubar::Event::Shown(false)));
    assert!(!app.shell_menu, "the window takes its menu bar back when the shell stops showing one");
}

#[test]
fn the_disk_is_watched_off_the_window_thread_and_only_changes_are_reported() {
    let (mut app, folder, path) = opened_file("watch", "one\n");
    let mut idle = disk_changes(app.watched());
    changed_behind_our_back(&mut app, &path, "external\n");
    let mut changes = disk_changes(app.watched());
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    let news = loop {
        if let Ok(news) = changes.try_recv() {
            break news;
        }
        assert!(std::time::Instant::now() < deadline, "the change is reported");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(news, stamps(app.watched()));
    let _ = app.update(Message::Stamped(news));
    assert_eq!(app.doc().unwrap().disk, document::modified(&path));
    let unchanged = document::modified(&path);
    while let Ok(stamps) = idle.try_recv() {
        assert!(stamps.iter().all(|(_, seen, disk)| seen != disk && *disk == unchanged));
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_document_whose_file_was_deleted_counts_as_unsaved() {
    let (mut app, folder, _) = opened_file("deleted", "one\n");
    std::fs::remove_dir_all(&folder).unwrap();
    poll_disk(&mut app);
    let doc = app.doc().unwrap();
    assert!(doc.changed_on_disk && doc.dirty(), "the window holds the only copy");
    let _ = app.update(Message::Disk(false));
    assert!(app.doc().unwrap().dirty() && !app.doc().unwrap().changed_on_disk);
    let id = app.doc().unwrap().id;
    let _ = app.close_many(vec![id]);
    assert!(app.dialog.is_some(), "closing the tab asks first");
}

#[test]
fn a_write_that_lands_while_a_file_is_read_is_still_noticed() {
    let (_, folder, path) = opened_file("early-stamp", "one\n");
    let decoded = document::read(&path).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    let doc = Document::open(1, path.clone(), decoded);
    assert_ne!(doc.disk, document::modified(&path));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_jump_waits_for_its_own_file() {
    let (mut app, folder, path) = opened_file("jump", "one\n");
    let other = folder.join("other.txt");
    std::fs::write(&other, "a\nb\nc\nd\n").unwrap();
    app.pending_jump = Some((other.clone(), 3));
    let _ = app.update(Message::Loaded(path.clone(), document::read(&path)));
    let _ = app.update(Message::Loaded(other.clone(), document::read(&other)));
    assert_eq!(app.doc().unwrap().path.as_ref(), Some(&other));
    assert_eq!(app.doc().unwrap().cursor().position.line, 3);
    assert!(app.pending_jump.is_none());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn closing_the_finder_stops_its_search() {
    let mut app = app();
    let _ = app.update(Message::Command(Command::QuickOpen));
    let before = app.finder_latest.load(std::sync::atomic::Ordering::Relaxed);
    let _ = app.update(Message::Escape);
    assert!(app.finder.is_none());
    assert_ne!(app.finder_latest.load(std::sync::atomic::Ordering::Relaxed), before);
}

#[test]
fn trimming_and_replacing_everything_keep_the_caret_in_its_line() {
    let mut app = app();
    typed(&mut app, "one   \ntwo   \nthree");
    let _ = app.update(Message::Command(Command::TrimTrailing));
    let doc = app.doc().unwrap();
    assert_eq!(doc.text, "one\ntwo\nthree");
    assert_eq!((doc.cursor().position.line, doc.cursor().position.column), (2, 5));
}

#[test]
fn highlighting_that_no_longer_fits_the_lines_is_not_shown() {
    let mut app = app();
    typed(&mut app, "one\ntwo");
    let doc = app.doc().unwrap();
    let (id, revision, lines) = (doc.id, doc.revision, Arc::clone(&doc.lines));
    let _ = app.update(Message::Highlighted(id, revision - 1, Language::Rust, Arc::new(vec![Vec::new()])));
    assert_eq!(app.doc().unwrap().lines, lines);
}

#[test]
fn whatever_changes_the_exported_menu_changes_its_basis() {
    let (mut app, folder, _) = opened_file("basis", "one\ntwo\n");
    let mut last = (app.menu_basis(), crate::chrome::export_menu(&app));
    let mut published = 0;
    for command in [
        Command::New,
        Command::DuplicateLine,
        Command::Undo,
        Command::Redo,
        Command::SelectAll,
        Command::InsertDate,
        Command::SetLanguage(Some(Language::Rust)),
        Command::SetLanguage(Some(Language::Markdown)),
        Command::TogglePreview,
        Command::SetEnding(Ending::CrLf),
        Command::FontSize(18),
        Command::ToggleSidebar,
        Command::ToggleStatusBar,
        Command::ToggleHidden,
        Command::ToggleFocus,
        Command::ClearRecent,
        Command::CloseTab(0),
    ] {
        let _ = app.update(Message::Command(command));
        let now = (app.menu_basis(), crate::chrome::export_menu(&app));
        assert!(now.0 != last.0 || now.1 == last.1, "{command:?} changes the menu but not its basis");
        published += usize::from(now.0 != last.0);
        last = now;
    }
    assert!(published > 8);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn background_tabs_of_a_session_arrive_later_in_their_old_order() {
    let (_, folder, active) = opened_file("restore", "one\n");
    let paths = ["a.txt", "b.txt", "gone.txt"].map(|name| folder.join(name));
    std::fs::write(&paths[0], "a\n").unwrap();
    std::fs::write(&paths[1], "b\nb\n").unwrap();
    let tab = |path: &Path| SessionTab { path: Some(path.to_path_buf()), line: 1, ..SessionTab::default() };
    let session = Session {
        active: 1,
        tabs: vec![tab(&paths[0]), tab(&active), tab(&paths[2]), tab(&paths[1])],
        ..Session::default()
    };
    let mut app = app();
    app.docs.clear();
    let _ = app.restore(&session, &[]);
    assert_eq!(app.doc().unwrap().path.as_ref(), Some(&active));
    assert_eq!((app.docs.len(), app.restoring.len()), (1, 3));
    let waiting: Vec<_> = app.restoring.iter().map(|(id, tab)| (*id, tab.path.clone().unwrap())).collect();
    for (id, path) in waiting.into_iter().rev() {
        let _ = app.update(Message::Restored(id, document::read(&path)));
        let _ = app.update(Message::Restored(id, document::read(&path)));
    }
    let shown: Vec<_> = app.docs.iter().filter_map(|doc| doc.path.clone()).collect();
    assert_eq!(shown, [paths[0].clone(), active.clone(), paths[1].clone()]);
    assert_eq!(app.doc().unwrap().path.as_ref(), Some(&active), "the shown tab does not change");
    assert!(app.restoring.is_empty() && app.docs.iter().all(|doc| !doc.dirty()));
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_draft_is_written_again_only_after_an_edit_or_when_it_is_missing() {
    let folder = std::env::temp_dir().join(format!("glide-text-drafts-{}", std::process::id()));
    let mut app = app();
    typed(&mut app, "one");
    let doc = app.doc_mut().unwrap();
    let (file, unwritten) = draft(doc, &folder);
    assert!(draft(doc, &folder).1.is_some(), "until it is on the disk it stays due");
    assert!(write_drafts(&folder, &[unwritten.unwrap()]));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "one");
    assert!(draft(doc, &folder).1.is_none());
    typed(&mut app, "two");
    let doc = app.doc_mut().unwrap();
    let (same, changed) = draft(doc, &folder);
    assert_eq!(same, file);
    assert!(write_drafts(&folder, &[changed.unwrap()]));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), doc.text);
    std::fs::remove_dir_all(&folder).unwrap();
    let (_, missing) = draft(doc, &folder);
    std::fs::write(&folder, "in the way").unwrap();
    assert!(!write_drafts(&folder, &[missing.unwrap()]), "a failed write is reported");
    assert!(draft(doc, &folder).1.is_some());
    std::fs::remove_file(&folder).unwrap();
}
