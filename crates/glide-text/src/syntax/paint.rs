use std::ops::Range;
use std::sync::Arc;

use glide_sdk::theme::{TokenColor, Tokens};
use iced::advanced::text::highlighter;
use iced::{Color, Font};

use super::{Lines, Style, Tint, line_starts};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub(super) tints: [Color; Tint::COUNT],
    pub(super) found: Color,
    pub(super) current: Color,
    font: Font,
}

impl Palette {
    #[must_use]
    pub fn new(tokens: &Tokens, font: Font) -> Self {
        let ansi = tokens.terminal_ansi();
        let color = |color: TokenColor| {
            let [r, g, b, a] = color.0;
            Color { r, g, b, a }
        };
        let tints = [
            color(tokens.fg_3),
            color(ansi[2]),
            color(ansi[6]),
            color(ansi[5]),
            color(ansi[6]),
            color(ansi[4]),
            color(ansi[3]),
            color(ansi[1]),
            color(ansi[3]),
            color(ansi[1]),
            color(tokens.fg_2),
            color(tokens.acc_text),
            color(tokens.acc_text),
            color(ansi[4]),
            color(ansi[6]),
            color(ansi[4]),
            color(tokens.warn),
        ];
        Self { tints, found: color(tokens.warn), current: color(tokens.acc_text), font }
    }

    fn mark(&self, current: bool) -> Highlight {
        let font = Font { weight: iced::font::Weight::Bold, ..self.font };
        Highlight { color: Some(if current { self.current } else { self.found }), font: Some(font) }
    }

    #[must_use]
    pub fn format(&self, style: Style) -> Highlight {
        let font = (style.bold || style.italic).then_some(Font {
            weight: if style.bold { iced::font::Weight::Bold } else { self.font.weight },
            style: if style.italic { iced::font::Style::Italic } else { self.font.style },
            ..self.font
        });
        Highlight { color: style.tint.map(|tint| self.tints[tint as usize]), font }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Highlight {
    pub color: Option<Color>,
    pub font: Option<Font>,
}

impl Highlight {
    #[must_use]
    pub fn to_format(&self, _: &iced::Theme) -> highlighter::Format<Font> {
        highlighter::Format { color: self.color, font: self.font }
    }
}

pub(crate) type Marks = Vec<(usize, Range<usize>, bool)>;

#[must_use]
pub fn marks(text: &str, found: &[Range<usize>], current: Option<usize>) -> Marks {
    let starts = line_starts(text);
    let mut marks = Marks::new();
    for (index, range) in found.iter().enumerate() {
        let mut start = range.start;
        while start < range.end {
            let line = starts.partition_point(|&at| at <= start).saturating_sub(1);
            let line_end = starts.get(line + 1).map_or(text.len(), |next| next - 1);
            let end = range.end.min(line_end);
            if end > start {
                marks.push((line, start - starts[line]..end - starts[line], current == Some(index)));
            }
            start = line_end.max(end) + 1;
        }
    }
    marks
}

#[derive(Debug, Clone)]
pub struct Settings {
    pub lines: Arc<Lines>,
    pub revision: u64,
    pub palette: Palette,
    pub marks: Arc<Marks>,
    pub marked: u64,
}

impl PartialEq for Settings {
    fn eq(&self, other: &Self) -> bool {
        self.revision == other.revision && self.palette == other.palette && self.marked == other.marked
    }
}

pub(crate) struct Bridge {
    pub(super) lines: Arc<Lines>,
    pub(super) palette: Palette,
    pub(super) marks: Arc<Marks>,
    pub(super) marked: u64,
    pub(super) current: usize,
}

fn first_marked(marks: &Marks) -> usize {
    marks.first().map_or(usize::MAX, |(line, _, _)| *line)
}

pub(super) fn clamp(line: &str, range: &Range<usize>) -> Option<Range<usize>> {
    let mut start = range.start.min(line.len());
    let mut end = range.end.min(line.len());
    while !line.is_char_boundary(start) {
        start -= 1;
    }
    while !line.is_char_boundary(end) {
        end += 1;
    }
    (end > start).then_some(start..end)
}

impl highlighter::Highlighter for Bridge {
    type Settings = Settings;
    type Highlight = Highlight;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Highlight)>;

    fn new(settings: &Self::Settings) -> Self {
        Self {
            lines: Arc::clone(&settings.lines),
            palette: settings.palette,
            marks: Arc::clone(&settings.marks),
            marked: settings.marked,
            current: 0,
        }
    }

    fn update(&mut self, settings: &Self::Settings) {
        let first = if settings.palette == self.palette {
            self.lines.iter().zip(settings.lines.iter()).position(|(old, new)| old != new).unwrap_or_else(|| {
                if self.lines.len() == settings.lines.len() {
                    usize::MAX
                } else {
                    self.lines.len().min(settings.lines.len())
                }
            })
        } else {
            0
        };
        let first = if settings.marked == self.marked {
            first
        } else {
            first.min(first_marked(&self.marks)).min(first_marked(&settings.marks))
        };
        self.lines = Arc::clone(&settings.lines);
        self.palette = settings.palette;
        self.marks = Arc::clone(&settings.marks);
        self.marked = settings.marked;
        self.current = self.current.min(first);
    }

    fn change_line(&mut self, line: usize) {
        self.current = self.current.min(line);
    }

    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        let mut spans: Vec<_> = self
            .lines
            .get(self.current)
            .map(|spans| {
                spans
                    .iter()
                    .filter_map(|(range, style)| Some((clamp(line, range)?, self.palette.format(*style))))
                    .collect()
            })
            .unwrap_or_default();
        let from = self.marks.partition_point(|(index, _, _)| *index < self.current);
        for (_, range, current) in self.marks[from..].iter().take_while(|(index, _, _)| *index == self.current) {
            if let Some(range) = clamp(line, range) {
                spans.push((range, self.palette.mark(*current)));
            }
        }
        self.current += 1;
        spans.into_iter()
    }

    fn current_line(&self) -> usize {
        self.current
    }
}
