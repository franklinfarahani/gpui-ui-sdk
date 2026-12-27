//! Grapheme positions for lines whose logical byte offsets do not increase
//! from left to right. GPUI’s `x_for_index` assumes increasing glyph indices.

use gpui::{Pixels, ShapedRun, px};
use std::ops::Range;
use unicode_bidi::ParagraphBidiInfo;
use unicode_segmentation::UnicodeSegmentation;

/// Word movement follows the base direction of the paragraph containing
/// the active caret, even inside an oppositely directed run.
pub(crate) fn word_arrow(text: &str, caret: usize, right: bool) -> usize {
    let start = text[..caret].rfind('\n').map_or(0, |i| i + 1);
    let mut paragraphs = text[start..].split('\n');
    let paragraph = paragraphs.next().unwrap();
    let rtl = unicode_bidi::get_base_direction(paragraph) == unicode_bidi::Direction::Rtl;
    let forward = right != rtl;
    if forward && caret == start + paragraph.len() {
        let Some(next) = paragraphs.next() else {
            return caret;
        };
        // At a hard break, stop at the next word's start unless the
        // next paragraph has leading space, which continues the step.
        return caret
            + 1
            + if next.starts_with(char::is_whitespace) {
                word_boundary(next, 0, true)
            } else {
                0
            };
    }
    if !forward && paragraph.is_empty() {
        return start.saturating_sub(1);
    }
    start + word_boundary(paragraph, caret - start, forward)
}

pub(crate) fn word_boundary(text: &str, caret: usize, forward: bool) -> usize {
    let mut words = text.unicode_word_indices();
    if forward {
        words
            .map(|(start, word)| start + word.len())
            .find(|&end| end > caret)
            .unwrap_or(text.len())
    } else {
        words
            .rfind(|&(start, _)| start < caret)
            .map_or(0, |(start, _)| start)
    }
}

#[derive(Debug)]
pub(crate) struct VisualLine {
    // One primary insertion point per grapheme boundary, in paint order.
    stops: Vec<(usize, Pixels)>,
    // Logical bytes of the grapheme between each pair of visual stops.
    cells: Vec<Range<usize>>,
    paragraph_rtl: bool,
}

/// Resolve embedding levels and index the shaped glyphs once per paragraph.
/// Wrapped lines share both, even when glyph indices run backwards.
pub(crate) struct VisualParagraph<'a> {
    bidi: ParagraphBidiInfo<'a>,
    glyphs: Vec<(usize, Pixels)>,
}

impl<'a> VisualParagraph<'a> {
    pub(crate) fn new(text: &'a str, runs: &[ShapedRun]) -> Option<Self> {
        if text.is_ascii() {
            return None;
        }
        let bidi = ParagraphBidiInfo::new(text, None);
        if !bidi.has_rtl() {
            return None;
        }
        let mut glyphs: Vec<_> = runs
            .iter()
            .flat_map(|run| &run.glyphs)
            .map(|glyph| (glyph.index, glyph.position.x))
            .collect();
        glyphs.sort_unstable_by_key(|&(index, _)| index);
        Some(Self { bidi, glyphs })
    }

    pub(crate) fn line(&self, row: Range<usize>, width: Pixels) -> Option<VisualLine> {
        let bidi = &self.bidi;
        let text = bidi.text.get(row.clone())?;
        if text.is_empty() {
            return None;
        }
        let mut offsets: Vec<_> = text.grapheme_indices(true).map(|(i, _)| i).collect();
        let levels: Vec<_> = offsets.iter().map(|i| bidi.levels[row.start + i]).collect();
        offsets.push(text.len());

        // A run boundary uses the lower embedding level. In particular the
        // two ends of an embedded RTL phrase remain next to the surrounding
        // text, while movement inside it visits graphemes in reverse order.
        let mut edges = Vec::with_capacity(offsets.len());
        edges.push(bidi.paragraph_level);
        edges.extend(levels.windows(2).map(|pair| pair[0].min(pair[1])));
        edges.push(bidi.paragraph_level);
        let order = ParagraphBidiInfo::reorder_visual(&levels);
        let cells = order.iter().map(|&i| offsets[i]..offsets[i + 1]).collect();

        // Cluster starts are in physical coordinates. Combining glyphs
        // belong to the preceding grapheme. Interpolate missing boundaries
        // inside a shaped ligature without permitting a split grapheme.
        let mut starts = vec![None; levels.len()];
        let first = self.glyphs.partition_point(|&(index, _)| index < row.start);
        let last = self.glyphs.partition_point(|&(index, _)| index < row.end);
        for &(index, x) in &self.glyphs[first..last] {
            let i = offsets.partition_point(|&x| x <= index - row.start) - 1;
            starts[i] = Some(starts[i].map_or(x, |old: Pixels| old.min(x)));
        }
        let mut positions: Vec<_> = order.iter().filter_map(|&i| starts[i]).collect();
        positions.sort_by(|a, b| f32::from(*a).total_cmp(&f32::from(*b)));
        let origin = positions.first().copied().unwrap_or_default();
        let mut anchors = vec![(0, px(0.))];
        let mut positions = positions.into_iter();
        for (index, &i) in order.iter().enumerate() {
            if starts[i].is_some()
                && let Some(x) = positions.next()
                && index != 0
            {
                anchors.push((index, (x - origin).clamp(px(0.), width)));
            }
        }
        anchors.push((levels.len(), width));
        let visual = ParagraphBidiInfo::reorder_visual(&edges);
        let mut stops = Vec::with_capacity(visual.len());
        for span in anchors.windows(2) {
            let (left, x) = span[0];
            let (right, end) = span[1];
            for (step, &index) in visual[left..right].iter().enumerate() {
                let fraction = step as f32 / (right - left) as f32;
                stops.push((offsets[index], x + (end - x) * fraction));
            }
        }
        stops.push((offsets[visual[levels.len()]], width));
        Some(VisualLine {
            stops,
            cells,
            paragraph_rtl: bidi.paragraph_level.is_rtl(),
        })
    }
}

impl VisualLine {
    /// Compare the two insertion points in paint order. A selection that
    /// continues on another line follows the starting paragraph's direction.
    pub(crate) fn reversed(&self, selection: Range<usize>) -> bool {
        let Some(start) = self.stops.iter().position(|&(at, _)| at == selection.start) else {
            return self.paragraph_rtl;
        };
        self.stops
            .iter()
            .position(|&(at, _)| at == selection.end)
            .map_or(self.paragraph_rtl, |end| end < start)
    }

    pub(crate) fn x(&self, byte: usize) -> Pixels {
        self.stops
            .iter()
            .min_by_key(|(at, _)| at.abs_diff(byte))
            .unwrap()
            .1
    }

    pub(crate) fn hit(&self, x: Pixels) -> usize {
        let i = self.stops.partition_point(|(_, at)| *at < x);
        let left = self.stops[i.saturating_sub(1)];
        let right = self.stops[i.min(self.stops.len() - 1)];
        if x - left.1 < right.1 - x {
            left.0
        } else {
            right.0
        }
    }

    pub(crate) fn step(&self, byte: usize, right: bool) -> Option<usize> {
        let index = self.stops.iter().position(|(at, _)| *at == byte)?;
        let next = if right {
            index + 1
        } else {
            index.checked_sub(1)?
        };
        self.stops.get(next).map(|&(offset, _)| offset)
    }

    pub(crate) fn spans(&self, selected: Range<usize>) -> Vec<Range<Pixels>> {
        let mut spans: Vec<Range<Pixels>> = Vec::new();
        for (index, cell) in self.cells.iter().enumerate() {
            if selected.start < cell.end && cell.start < selected.end {
                let start = self.stops[index].1;
                let end = self.stops[index + 1].1;
                if let Some(previous) = spans.last_mut()
                    && previous.end == start
                {
                    previous.end = end;
                } else {
                    spans.push(start..end);
                }
            }
        }
        spans
    }
}
