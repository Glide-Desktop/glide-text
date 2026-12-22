use std::path::PathBuf;
use std::time::SystemTime;

use iced::widget::text_editor::{Action, Edit, Position};

use super::codec::DAMAGE_LIMIT;
use super::{
    Document, Encoding, Ending, Hazard, LoadError, damaged_utf8, decode, encode, fits, mirror, offset, position, write,
};
use crate::history::{History, Kind};
use crate::syntax::{self, Language};

#[test]
fn decoding_keeps_the_encoding_bom_and_dominant_line_ending() {
    let decoded = decode(b"one\r\ntwo\r\nthree").unwrap();
    assert_eq!(decoded.text, "one\ntwo\nthree");
    assert_eq!(decoded.ending, Ending::CrLf);
    let bom = decode("\u{feff}привіт".as_bytes()).unwrap();
    assert!(bom.bom);
    assert_eq!(bom.text, "привіт");
    let utf16 = decode(&[0xff, 0xfe, b'h', 0, b'i', 0]).unwrap();
    assert_eq!((utf16.text.as_str(), utf16.encoding), ("hi", Encoding::Utf16Le));
    assert_eq!(decode(&[0xff, 0xfe, b'h', 0, b'i']), Err(LoadError::Corrupt));
    assert_eq!(decode(&[0xfe, 0xff, 0xd8, 0x00]), Err(LoadError::Corrupt));
    let latin = decode(&[b'c', b'a', b'f', 0xe9]).unwrap();
    assert_eq!((latin.text.as_str(), latin.encoding, latin.suspect), ("café", Encoding::Latin1, false));
    assert_eq!(decode(b"\x7fELF\x00\x00"), Err(LoadError::Binary));
}

#[test]
fn encoding_round_trips_every_format() {
    for (encoding, bom) in
        [(Encoding::Utf8, false), (Encoding::Utf8, true), (Encoding::Utf16Le, true), (Encoding::Utf16Be, true)]
    {
        for ending in [Ending::Lf, Ending::CrLf] {
            let bytes = encode("рядок\nдругий", encoding, bom, ending);
            let back = decode(&bytes).unwrap();
            assert_eq!(back.text, "рядок\nдругий");
            assert_eq!((back.encoding, back.bom), (encoding, bom));
            assert_eq!(back.ending, ending);
        }
    }
    assert!(fits("café", Encoding::Latin1));
    assert!(!fits("кафе", Encoding::Latin1));
}

#[test]
fn offsets_and_positions_agree_on_multibyte_lines() {
    let text = "аб\ncd\nїж";
    for at in [0, 2, 4, 5, 7, 8, 10, 12] {
        assert_eq!(offset(text, position(text, at)), at);
    }
    assert_eq!(position(text, 8), Position { line: 2, column: 0 });
    assert_eq!(offset(text, Position { line: 9, column: 0 }), text.len());
    assert_eq!(offset(text, Position { line: 0, column: 99 }), 4);
}

#[test]
fn edits_undo_and_redo_through_the_editor_content() {
    let mut document = Document::new(1, 1);
    for c in "привіт світ".chars() {
        document.perform(Action::Edit(Edit::Insert(c)));
    }
    assert_eq!(document.text, "привіт світ");
    assert!(document.dirty());
    document.perform(Action::Edit(Edit::Enter));
    document.perform(Action::Edit(Edit::Insert('x')));
    assert_eq!(document.text, "привіт світ\nx");
    assert!(document.undo());
    assert!(document.undo());
    assert_eq!(document.text, "привіт світ");
    assert!(document.undo());
    assert_eq!(document.text, "привіт");
    assert!(document.redo());
    assert_eq!(document.text, "привіт світ");
    assert_eq!(mirror(&document.content), document.text);
}

#[test]
fn replacing_a_range_and_saving_marks_it_clean() {
    let mut document = Document::new(1, 1);
    document.set_text("one two three".into());
    document.replace(4..7, "2", Kind::Other);
    document.select(4..5);
    assert_eq!(document.text, "one 2 three");
    assert_eq!(document.selected(), 4..5);
    assert!(document.dirty());
    document.mark_saved(PathBuf::from("/tmp/x.txt"), SystemTime::now());
    assert!(!document.dirty());
    document.undo();
    assert!(document.dirty());
}

#[test]
fn a_document_stays_modified_after_the_budget_evicts_its_first_edit_and_the_rest_is_undone() {
    let mut document = Document::new(1, 1);
    document.history = History::with_budget(8);
    for chunk in ["aaaa", "bbbb", "cccc"] {
        let end = document.text.len();
        document.replace(end..end, chunk, Kind::Other);
    }
    while document.undo() {}
    assert_eq!(document.text, "aaaa", "the oldest edit is still applied");
    assert!(document.dirty(), "the evicted edit was never saved");
}

#[test]
fn a_highlight_computed_for_another_language_is_not_installed() {
    let mut document = Document::new(1, 1);
    document.set_text("# Title\n".into());
    document.pinned = Some(Language::Plain);
    let markdown = syntax::highlight(Language::Markdown, &document.text);
    assert!(markdown[0].iter().any(|(_, style)| style.tint == Some(syntax::Tint::Heading)));
    document.install(document.revision, Language::Markdown, markdown);
    assert!(document.stale(), "a result for the old language leaves the document waiting for its own");
    assert!(document.lines.iter().all(Vec::is_empty));
    document.install(document.revision, Language::Plain, vec![Vec::new(); 2]);
    assert!(!document.stale());
}

#[test]
fn typing_while_a_save_is_in_flight_keeps_the_document_dirty() {
    let mut document = Document::new(1, 1);
    for c in "ab".chars() {
        document.perform(Action::Edit(Edit::Insert(c)));
    }
    let written = document.save_point();
    document.perform(Action::Edit(Edit::Insert('c')));
    assert_ne!(document.history.generation(), written, "the keystroke after the snapshot is its own step");
    document.saved = written;
    assert!(document.dirty(), "the 'c' never reached the disk");
    assert!(document.undo());
    assert_eq!(document.text, "ab");
    assert!(!document.dirty());
}

#[test]
fn utf8_with_a_few_broken_bytes_opens_as_latin1_but_is_flagged() {
    let mut bytes = "привіт, світ".as_bytes().to_vec();
    bytes.push(0xff);
    let decoded = decode(&bytes).unwrap();
    assert_eq!(decoded.encoding, Encoding::Latin1);
    assert!(decoded.suspect);
    assert_eq!(encode(&decoded.text, decoded.encoding, decoded.bom, decoded.ending), bytes);
    let mut with_bom = b"\xef\xbb\xbf".to_vec();
    with_bom.extend_from_slice(&bytes);
    assert!(decode(&with_bom).unwrap().suspect, "a BOM in front of damaged UTF-8 is flagged too");
}

#[test]
fn genuine_latin1_and_heavily_broken_files_are_not_flagged() {
    let french = decode(b"caf\xe9 cr\xe8me br\xfbl\xe9e").unwrap();
    assert_eq!(french.encoding, Encoding::Latin1);
    assert!(!french.suspect);
    assert!(!damaged_utf8("чисто".as_bytes()));
    let noisy: Vec<u8> = "я".bytes().chain(std::iter::repeat_n(0xff, DAMAGE_LIMIT + 1)).collect();
    assert!(!damaged_utf8(&noisy));
}

#[test]
fn a_latin1_document_asks_before_turning_into_utf8() {
    let mut document = Document::open(1, PathBuf::from("/nonexistent/x.txt"), decode(b"caf\xe9").unwrap());
    assert_eq!(document.hazard(), None);
    document.perform(Action::Edit(Edit::Insert('ж')));
    assert_eq!(document.hazard(), Some(Hazard::Convert));
    assert_eq!(document.encoding, Encoding::Latin1, "nothing changes until the user agrees");
    document.accept(Hazard::Convert);
    assert_eq!((document.encoding, document.hazard()), (Encoding::Utf8, None));
}

#[test]
fn a_suspect_document_asks_once_and_then_keeps_latin1() {
    let bytes = ["ї".as_bytes(), b"\xff"].concat();
    let mut document = Document::open(1, PathBuf::from("/nonexistent/x.txt"), decode(&bytes).unwrap());
    assert_eq!(document.hazard(), Some(Hazard::Suspect));
    document.accept(Hazard::Suspect);
    assert_eq!((document.encoding, document.hazard()), (Encoding::Latin1, None));
    assert_eq!(document.bytes(), bytes);
}

#[test]
fn saving_writes_through_a_temporary_file_and_keeps_the_mode() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join(format!("glide-text-save-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("script.sh");
    std::fs::write(&path, "old").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    write(&path, b"new").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o755);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1, "no temporary file is left behind");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn saving_in_a_locked_folder_rewrites_the_file_in_place() {
    use std::os::unix::fs::PermissionsExt;
    let folder = std::env::temp_dir().join(format!("glide-text-locked-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("notes.txt");
    std::fs::write(&path, "middle").unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o555)).unwrap();
    let longer = write(&path, b"much longer text").map(|_| std::fs::read_to_string(&path).unwrap());
    let shorter = write(&path, b"tiny").map(|_| std::fs::read_to_string(&path).unwrap());
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(longer.unwrap(), "much longer text");
    assert_eq!(shorter.unwrap(), "tiny");
}
