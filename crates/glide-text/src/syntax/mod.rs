mod language;
mod paint;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::ops::Range;
use std::sync::OnceLock;

use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent};

pub use language::Language;
pub(crate) use paint::{Bridge, Marks};
pub use paint::{Highlight, Palette, Settings, marks};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tint {
    Comment,
    String,
    Escape,
    Keyword,
    Type,
    Function,
    Constant,
    Property,
    Attribute,
    Tag,
    Punctuation,
    Marker,
    Heading,
    Link,
    Code,
    Reference,
    Note,
}

impl Tint {
    const COUNT: usize = 17;
}

const NOTE_WORDS: [&str; 6] = ["TODO", "FIXME", "HACK", "XXX", "BUG", "NOTE"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub tint: Option<Tint>,
    pub bold: bool,
    pub italic: bool,
}

const fn tint(tint: Tint) -> Style {
    Style { tint: Some(tint), bold: false, italic: false }
}

const fn strong(tint: Tint) -> Style {
    Style { tint: Some(tint), bold: true, italic: false }
}

const PLAIN: Style = Style { tint: None, bold: false, italic: false };

const NAMES: [(&str, Style); 50] = [
    ("attribute", tint(Tint::Attribute)),
    ("boolean", tint(Tint::Constant)),
    ("character", tint(Tint::String)),
    ("comment", Style { tint: Some(Tint::Comment), bold: false, italic: true }),
    ("conditional", strong(Tint::Keyword)),
    ("constant", tint(Tint::Constant)),
    ("constructor", tint(Tint::Type)),
    ("embedded", PLAIN),
    ("escape", tint(Tint::Escape)),
    ("exception", strong(Tint::Keyword)),
    ("float", tint(Tint::Constant)),
    ("function", tint(Tint::Function)),
    ("function.macro", tint(Tint::Keyword)),
    ("include", strong(Tint::Keyword)),
    ("keyword", strong(Tint::Keyword)),
    ("label", tint(Tint::Property)),
    ("module", tint(Tint::Type)),
    ("namespace", tint(Tint::Type)),
    ("number", tint(Tint::Constant)),
    ("operator", tint(Tint::Punctuation)),
    ("preproc", tint(Tint::Keyword)),
    ("property", tint(Tint::Property)),
    ("punctuation", tint(Tint::Punctuation)),
    ("punctuation.special", tint(Tint::Marker)),
    ("repeat", strong(Tint::Keyword)),
    ("string", tint(Tint::String)),
    ("string.escape", tint(Tint::Escape)),
    ("string.special", tint(Tint::Escape)),
    ("tag", tint(Tint::Tag)),
    ("type", strong(Tint::Type)),
    ("variable.builtin", tint(Tint::Constant)),
    ("text.title", strong(Tint::Heading)),
    ("text.literal", tint(Tint::Code)),
    ("text.uri", tint(Tint::Link)),
    ("text.reference", tint(Tint::Reference)),
    ("text.emphasis", Style { tint: None, bold: false, italic: true }),
    ("text.strong", Style { tint: None, bold: true, italic: false }),
    ("markup.heading", strong(Tint::Heading)),
    ("markup.raw", tint(Tint::Code)),
    ("markup.link.url", tint(Tint::Link)),
    ("markup.link", tint(Tint::Reference)),
    ("markup.italic", Style { tint: None, bold: false, italic: true }),
    ("markup.bold", Style { tint: None, bold: true, italic: false }),
    ("markup.list", tint(Tint::Marker)),
    ("markup.quote", Style { tint: Some(Tint::Comment), bold: false, italic: true }),
    ("tag.attribute", tint(Tint::Attribute)),
    ("tag.delimiter", tint(Tint::Punctuation)),
    ("type.builtin", strong(Tint::Type)),
    ("function.builtin", tint(Tint::Function)),
    ("keyword.directive", tint(Tint::Keyword)),
];

const INLINE_KEY: &str = "markdown_inline";

fn build(
    language: tree_sitter::Language, name: &str, highlights: &str, injections: &str,
) -> Option<HighlightConfiguration> {
    let mut config = HighlightConfiguration::new(language, name, highlights, injections, "").ok()?;
    config.configure(&NAMES.map(|(name, _)| name));
    Some(config)
}

fn config(key: &str) -> Option<&'static HighlightConfiguration> {
    static CONFIGS: [OnceLock<Option<HighlightConfiguration>>; Language::ALL.len()] =
        [const { OnceLock::new() }; Language::ALL.len()];
    static INLINE: OnceLock<Option<HighlightConfiguration>> = OnceLock::new();
    if key == INLINE_KEY {
        let inline = INLINE.get_or_init(|| {
            build(
                tree_sitter_md::INLINE_LANGUAGE.into(),
                INLINE_KEY,
                tree_sitter_md::HIGHLIGHT_QUERY_INLINE,
                tree_sitter_md::INJECTION_QUERY_INLINE,
            )
        });
        return inline.as_ref();
    }
    let at = Language::ALL.iter().position(|language| language.key() == key)?;
    let config = CONFIGS[at].get_or_init(|| {
        let language = Language::ALL[at];
        let (highlights, injections) = language.queries();
        build(language.grammar()?, language.key(), &highlights, &injections)
    });
    config.as_ref()
}

fn injected<'a>(name: &str) -> Option<&'a HighlightConfiguration> {
    if name == INLINE_KEY {
        return config(INLINE_KEY);
    }
    config(Language::from_key(name)?.key())
}

#[must_use]
pub fn available(language: Language) -> bool {
    language == Language::Plain || config(language.key()).is_some()
}

pub type Lines = Vec<Vec<(Range<usize>, Style)>>;

fn combine(stack: &[Style]) -> Style {
    let mut style = PLAIN;
    for layer in stack.iter().rev() {
        style.tint = style.tint.or(layer.tint);
        style.bold |= layer.bold;
        style.italic |= layer.italic;
    }
    style
}

#[must_use]
pub(crate) fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect()
}

fn push(lines: &mut Lines, starts: &[usize], text: &str, range: Range<usize>, style: Style) {
    let mut start = range.start;
    while start < range.end {
        let line = starts.partition_point(|&at| at <= start).saturating_sub(1);
        let line_start = starts[line];
        let line_end = starts.get(line + 1).map_or(text.len(), |next| next - 1);
        let end = range.end.min(line_end);
        if end > start
            && let Some(spans) = lines.get_mut(line)
        {
            let local = start - line_start..end - line_start;
            match spans.last_mut() {
                Some((last, previous)) if last.end == local.start && *previous == style => last.end = local.end,
                _ => spans.push((local, style)),
            }
        }
        start = line_end.max(end) + 1;
    }
}

#[must_use]
pub fn highlight(language: Language, text: &str) -> Lines {
    thread_local! {
        static HIGHLIGHTER: RefCell<tree_sitter_highlight::Highlighter> =
            RefCell::new(tree_sitter_highlight::Highlighter::new());
    }
    let starts = line_starts(text);
    let mut lines: Lines = vec![Vec::new(); starts.len()];
    let Some(config) = config(language.key()) else { return lines };
    HIGHLIGHTER.with_borrow_mut(|highlighter| {
        let Ok(events) = highlighter.highlight(config, text.as_bytes(), None, None, injected) else {
            return;
        };
        let mut stack = Vec::new();
        for event in events {
            match event {
                Ok(HighlightEvent::HighlightStart(highlight)) => stack.push(NAMES[highlight.0].1),
                Ok(HighlightEvent::HighlightEnd) => {
                    stack.pop();
                }
                Ok(HighlightEvent::Source { start, end }) => {
                    let style = combine(&stack);
                    if style != PLAIN {
                        push(&mut lines, &starts, text, start..end, style);
                    }
                }
                Err(_) => break,
            }
        }
    });
    mark_notes(&mut lines, text);
    lines
}

fn split_notes(line: &str, range: Range<usize>, style: Style, out: &mut Vec<(Range<usize>, Style)>) {
    let Some(comment) = line.get(range.clone()) else {
        out.push((range, style));
        return;
    };
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut at = 0;
    let mut start = None;
    for (index, c) in comment.char_indices().chain(std::iter::once((comment.len(), ' '))) {
        match (start, word(c)) {
            (None, true) => start = Some(index),
            (Some(from), false) => {
                start = None;
                if NOTE_WORDS.contains(&&comment[from..index]) {
                    if from > at {
                        out.push((range.start + at..range.start + from, style));
                    }
                    out.push((range.start + from..range.start + index, strong(Tint::Note)));
                    at = index;
                }
            }
            _ => {}
        }
    }
    if at < comment.len() {
        out.push((range.start + at..range.end, style));
    }
}

fn mark_notes(lines: &mut Lines, text: &str) {
    let rows: Vec<&str> = text.split('\n').collect();
    for (row, spans) in lines.iter_mut().enumerate() {
        let Some(line) = rows.get(row) else { continue };
        if !NOTE_WORDS.iter().any(|word| line.contains(word)) {
            continue;
        }
        let mut marked = Vec::with_capacity(spans.len() + 2);
        for (range, style) in spans.drain(..) {
            if style.tint == Some(Tint::Comment) {
                split_notes(line, range, style, &mut marked);
            } else {
                marked.push((range, style));
            }
        }
        *spans = marked;
    }
}

pub fn nudge(line: &mut [(Range<usize>, Style)], start: usize, old_end: usize, new_end: usize) {
    let moved = |at: usize| if at >= old_end { at - old_end + new_end } else { at.min(start) };
    for (range, _) in line {
        *range = moved(range.start)..moved(range.end);
    }
}

#[must_use]
pub fn shift(lines: &Lines, at: usize, removed: usize, added: usize) -> Lines {
    let mut shifted = lines.clone();
    let at = at.min(shifted.len());
    let removed = removed.min(shifted.len() - at);
    shifted.splice(at..at + removed, std::iter::repeat_n(Vec::new(), added));
    shifted
}
