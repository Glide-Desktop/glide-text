use std::sync::Arc;

use glide_sdk::theme::Tokens;
use iced::Font;

use super::paint::clamp;
use super::{
    Bridge, INLINE_KEY, Language, Lines, Marks, PLAIN, Palette, Settings, Tint, available, config, highlight, marks,
    shift,
};

use iced::advanced::text::highlighter::Highlighter as _;

fn tints(language: Language, text: &str) -> Vec<(usize, String, Option<Tint>)> {
    let lines: Vec<&str> = text.split('\n').collect();
    highlight(language, text)
        .into_iter()
        .enumerate()
        .flat_map(|(index, spans)| {
            let line = lines[index];
            spans.into_iter().map(move |(range, style)| (index, line[range].to_string(), style.tint))
        })
        .collect()
}

#[test]
fn todo_words_in_comments_get_their_own_note_tint_and_nothing_else_does() {
    let found = |text: &str| -> Vec<(usize, String)> {
        tints(Language::Rust, text)
            .into_iter()
            .filter(|(_, _, tint)| *tint == Some(Tint::Note))
            .map(|(line, word, _)| (line, word))
            .collect()
    };
    assert_eq!(
        found("// TODO: fix\nfn a() {} // FIXME и HACK\n"),
        [(0, "TODO".to_string()), (1, "FIXME".to_string()), (1, "HACK".to_string())]
    );
    assert!(found("// todo and NOTES and TODOS\nlet x = \"TODO\";\n").is_empty());
    let spans = tints(Language::Rust, "// see TODO: x\n");
    let joined: String = spans.iter().map(|(_, text, _)| text.as_str()).collect();
    assert_eq!(joined, "// see TODO: x", "the split leaves no gaps and no overlaps");
}

#[test]
fn every_grammar_and_its_queries_compile() {
    for language in Language::ALL {
        assert!(available(language), "{} does not compile", language.name());
    }
    assert!(config(INLINE_KEY).is_some(), "the inline markdown grammar does not compile");
}

#[test]
fn rust_keywords_strings_and_comments_get_their_own_tints() {
    let spans = tints(Language::Rust, "fn main() {\n    let name = \"Глайд\"; // привіт\n}");
    assert!(spans.contains(&(0, "fn".into(), Some(Tint::Keyword))));
    assert!(spans.contains(&(1, "\"Глайд\"".into(), Some(Tint::String))));
    assert!(spans.contains(&(1, "// привіт".into(), Some(Tint::Comment))));
}

#[test]
fn markdown_highlights_headings_inline_code_and_fenced_code_through_injections() {
    let text = "# Заголовок\n\nТекст із `коду` і **жирним**.\n\n```rust\nfn main() {}\n```";
    let spans = tints(Language::Markdown, text);
    assert!(
        spans.iter().any(|(line, text, tint)| *line == 0 && text.contains("Заголовок") && *tint == Some(Tint::Heading))
    );
    assert!(
        spans.iter().any(|(line, text, tint)| *line == 2 && text.contains("коду") && *tint == Some(Tint::Code)),
        "{spans:?}"
    );
    assert!(spans.contains(&(5, "fn".into(), Some(Tint::Keyword))), "{spans:?}");
    assert!(
        spans.contains(&(5, "main".into(), Some(Tint::Function))),
        "the whole fence is highlighted, not just its first token: {spans:?}"
    );
    let lines = highlight(Language::Markdown, text);
    let strong = &text.split('\n').nth(2).unwrap();
    assert!(lines[2].iter().any(|(range, style)| style.bold && strong[range.clone()].contains("жирним")));
}

#[test]
fn spans_never_cross_a_line_and_never_cover_the_newline() {
    let text = "/* one\ntwo\nthree */ let x = 1;";
    let lines = highlight(Language::JavaScript, text);
    let source: Vec<&str> = text.split('\n').collect();
    for (index, spans) in lines.iter().enumerate() {
        for (range, _) in spans {
            assert!(range.end <= source[index].len());
        }
    }
    assert_eq!(&source[1][lines[1][0].0.clone()], "two");
}

#[test]
fn the_bridge_feeds_lines_in_order_and_restarts_from_the_first_changed_line() {
    let palette =
        Palette::new(&Tokens::new(glide_sdk::theme::Appearance::Dark, glide_sdk::theme::Accent::Blue), Font::MONOSPACE);
    let lines = Arc::new(highlight(Language::Rust, "fn a() {}\nfn b() {}\nfn c() {}"));
    let none = Arc::new(Marks::new());
    let settings = |lines, revision, marks: &Arc<Marks>, marked| Settings {
        lines,
        revision,
        palette,
        marks: Arc::clone(marks),
        marked,
    };
    let mut bridge = Bridge::new(&settings(Arc::clone(&lines), 1, &none, 0));
    for line in ["fn a() {}", "fn b() {}", "fn c() {}"] {
        assert!(bridge.highlight_line(line).next().is_some());
    }
    assert_eq!(bridge.current_line(), 3);
    let changed = Arc::new(highlight(Language::Rust, "fn a() {}\nlet b = 1;\nfn c() {}"));
    bridge.update(&settings(Arc::clone(&changed), 2, &none, 0));
    assert_eq!(bridge.current_line(), 1);
    bridge.change_line(0);
    assert_eq!(bridge.current_line(), 0);
    assert_eq!(bridge.highlight_line("fn").next().map(|(range, _)| range), Some(0..2));
    let text = "fn a() {}\nlet b = 1;\nfn c() {}";
    let found = Arc::new(marks(text, &[14..15, 24..25], Some(1)));
    assert_eq!(*found, vec![(1, 4..5, false), (2, 3..4, true)]);
    bridge.update(&settings(changed, 2, &found, 1));
    assert_eq!(bridge.current_line(), 1, "a new match restarts from its line");
    let _ = bridge.highlight_line("let b = 1;");
    let last: Vec<_> = bridge.highlight_line("fn c() {}").collect();
    assert_eq!(
        last.last().map(|(range, highlight)| (range.clone(), highlight.color)),
        Some((3..4, Some(palette.current)))
    );
}

#[test]
fn ranges_from_a_stale_parse_are_clamped_to_char_boundaries() {
    assert_eq!(clamp("Глайд", &(1..3)), Some(0..4));
    assert_eq!(clamp("ab", &(5..9)), None);
}

#[test]
fn shifting_keeps_the_lines_around_an_edit() {
    let lines: Lines = vec![vec![(0..1, PLAIN)], Vec::new(), vec![(0..2, PLAIN)]];
    let shifted = shift(&lines, 1, 0, 2);
    assert_eq!(shifted.len(), 5);
    assert_eq!(shifted[4], vec![(0..2, PLAIN)]);
    assert_eq!(shift(&lines, 0, 2, 0), vec![vec![(0..2, PLAIN)]]);
}

#[test]
fn aliases_from_fence_info_strings_resolve() {
    for (alias, language) in [("py", Language::Python), ("sh", Language::Bash), ("JS", Language::JavaScript)] {
        assert_eq!(Language::from_key(alias), Some(language));
    }
    assert_eq!(Language::from_key("brainfuck"), None);
}

#[test]
fn an_edit_inside_a_line_carries_its_colours_along() {
    let spans = |line: &str| highlight(Language::Rust, line).swap_remove(0);
    let mut line = spans("let a = \"b\";");
    super::nudge(&mut line, 5, 5, 8);
    assert_eq!(line, spans("let aaaa = \"b\";"), "typing");
    super::nudge(&mut line, 5, 8, 5);
    assert_eq!(line, spans("let a = \"b\";"), "deleting");
    super::nudge(&mut line, 2, 6, 3);
    assert!(line.iter().all(|(range, _)| range.start <= range.end));
}
