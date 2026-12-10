//! Line breaking of paragraphs (bubbles, help, journal), with the real fonts.

use std::ops::Range;
use std::sync::Arc;

use cosmic_text::Wrap;
use da_ui_model::{PointF, TextLine, TextSpan};

use super::{LINE_HEIGHT_EM, RunKey, State, Text};

/// The byte range of one line in the text of all spans, and its width.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LineRange {
    bytes: Range<usize>,
    width: f32,
}

/// One line of a [`Paragraph`].
#[derive(Clone, Debug, PartialEq)]
pub struct ParagraphLine {
    /// The parts of the input spans on this line, from left to right.
    pub spans: Vec<TextSpan>,
    /// The width in device pixels.
    pub width: f32,
}

/// Spans broken into lines at a width.
#[derive(Clone, Debug, PartialEq)]
pub struct Paragraph {
    pub lines: Vec<ParagraphLine>,
    /// The distance from one line to the next, in device pixels.
    pub line_height: f32,
}

impl Paragraph {
    /// The largest first visible line when only `max_lines` lines show (scrolling).
    #[must_use]
    pub fn max_first_line(&self, max_lines: usize) -> usize {
        self.lines.len().saturating_sub(max_lines)
    }

    /// The lines from `first_line`, at most `max_lines`, as scene lines. The first line box
    /// is at `origin`; each next line is `line_height` lower. Each baseline is where CSS puts
    /// it with this line height (half-leading).
    #[must_use]
    pub fn text_lines(&self, origin: PointF, first_line: usize, max_lines: usize) -> Vec<TextLine> {
        let mut y = origin.y;
        let mut lines = Vec::new();
        for line in self.lines.iter().skip(first_line).take(max_lines) {
            let size = line
                .spans
                .iter()
                .map(|span| span.style.size_px)
                .fold(0.0, f32::max);
            lines.push(TextLine {
                origin: PointF::new(
                    origin.x,
                    y + (self.line_height - size * LINE_HEIGHT_EM) / 2.0,
                ),
                spans: line.spans.clone(),
                max_width: None,
            });
            y += self.line_height;
        }
        lines
    }
}

impl Text {
    /// Breaks `spans` into lines of at most `max_width` px, at word ends. A `'\n'` starts a
    /// new line. A word wider than `max_width` goes alone on its line.
    #[must_use]
    pub fn wrap(&self, spans: &[TextSpan], max_width: f32, line_height: f32) -> Paragraph {
        let key = RunKey::new(
            spans.iter().map(|span| (span.text.as_str(), &span.style)),
            Some(max_width),
        );
        let ranges = self.state.borrow_mut().paragraph(&key);
        let lines = ranges
            .iter()
            .map(|range| ParagraphLine {
                spans: slice_spans(spans, &range.bytes),
                width: range.width,
            })
            .collect();
        Paragraph { lines, line_height }
    }
}

/// The parts of `spans` in `bytes` (offsets in the text of all spans).
fn slice_spans(spans: &[TextSpan], bytes: &Range<usize>) -> Vec<TextSpan> {
    let mut start = 0;
    let mut parts = Vec::new();
    for span in spans {
        let end = start + span.text.len();
        let from = bytes.start.max(start);
        let to = bytes.end.min(end);
        if from < to {
            parts.push(TextSpan {
                text: span.text[from - start..to - start].to_owned(),
                ..span.clone()
            });
        }
        start = end;
    }
    parts
}

impl State {
    pub(super) fn paragraph(&mut self, key: &RunKey) -> Arc<Vec<LineRange>> {
        if let Some(lines) = self.paragraphs.get(key) {
            return Arc::clone(lines);
        }
        let text: String = key.spans.iter().map(|(text, _)| text.as_str()).collect();
        let mut lines = Vec::new();
        let mut start = 0;
        for part in text.split('\n') {
            let end = start + part.len();
            self.break_part(key, start..end, &mut lines);
            start = end + 1;
        }
        let lines = Arc::new(lines);
        if self.paragraphs.len() >= super::CACHE_LIMIT {
            self.paragraphs.clear();
        }
        self.paragraphs.insert(key.clone(), Arc::clone(&lines));
        lines
    }

    /// Breaks the text in `part` (no `'\n'`) and adds its lines.
    fn break_part(&mut self, key: &RunKey, part: Range<usize>, lines: &mut Vec<LineRange>) {
        let mut offset = 0;
        let mut spans = Vec::new();
        for (text, style) in &key.spans {
            let (from, to) = (part.start.max(offset), part.end.min(offset + text.len()));
            if from < to {
                spans.push((text[from - offset..to - offset].to_owned(), *style));
            }
            offset += text.len();
        }
        if spans.is_empty() {
            lines.push(LineRange {
                bytes: part.start..part.start,
                width: 0.0,
            });
            return;
        }
        let part_key = RunKey {
            spans,
            width_bits: key.width_bits,
        };
        let buffer = self.buffer(&part_key, Wrap::Word);
        let runs: Vec<(usize, f32)> = buffer
            .layout_runs()
            .map(|run| {
                let start = run.glyphs.iter().map(|glyph| glyph.start).min();
                (start.unwrap_or(0), run.line_w)
            })
            .collect();
        let text: String = part_key
            .spans
            .iter()
            .map(|(text, _)| text.as_str())
            .collect();
        for (index, &(start, width)) in runs.iter().enumerate() {
            let end = runs.get(index + 1).map_or(text.len(), |next| next.0);
            let end = start + text[start..end].trim_end().len();
            lines.push(LineRange {
                bytes: part.start + start..part.start + end,
                width,
            });
        }
    }
}
