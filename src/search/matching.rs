use unicode_segmentation::UnicodeSegmentation;

pub use crate::collections::fuzzy_score;

/// How a query is matched against a label or keyword.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchMode {
    /// Match the first contiguous occurrence.
    #[default]
    Contains,
    /// Match a prefix after leading whitespace.
    StartsWith,
    /// Prefer contiguous word matches, falling back to a subsequence.
    Fuzzy,
    /// Leave filtering to the caller.
    Unfiltered,
}

/// A UTF-8 byte range in the original label.
pub type MatchRange = std::ops::Range<usize>;

/// A slice of a label and its highlighting state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchSegment<'a> {
    /// Original text.
    pub text: &'a str,
    /// Whether this slice matched the query.
    pub matched: bool,
}

/// Finds matches on grapheme boundaries in the original label.
#[must_use]
pub fn match_ranges(text: &str, query: &str, mode: MatchMode) -> Vec<MatchRange> {
    let query = crate::fold(query.trim());
    if query.is_empty() || mode == MatchMode::Unfiltered {
        return Vec::new();
    }

    let mut folded = String::new();
    let mut offsets = Vec::new();
    for (start, grapheme) in text.grapheme_indices(true) {
        let part = crate::fold(grapheme);
        offsets.extend(std::iter::repeat_n(
            start..start + grapheme.len(),
            part.len(),
        ));
        folded.push_str(&part);
    }
    let original = |start: usize, end: usize| offsets[start].start..offsets[end - 1].end;
    if mode == MatchMode::StartsWith {
        let trimmed = folded.trim_start_matches(|ch: char| ch <= ' ');
        let start = folded.len() - trimmed.len();
        return trimmed
            .starts_with(&query)
            .then(|| original(start, start + query.len()))
            .into_iter()
            .collect();
    }

    let mut contiguous = folded
        .char_indices()
        .map(|(index, _)| index)
        .filter(|&index| folded[index..].starts_with(&query));
    if let Some(first) = contiguous.next() {
        let start = if mode == MatchMode::Fuzzy {
            std::iter::once(first)
                .chain(contiguous)
                .find(|&index| {
                    index == 0 || b" -_/.:,()[]@#".contains(&folded.as_bytes()[index - 1])
                })
                .unwrap_or(first)
        } else {
            first
        };
        return vec![original(start, start + query.len())];
    }

    let mut ranges: Vec<MatchRange> = Vec::new();
    if mode == MatchMode::Fuzzy {
        let mut position = 0;
        for ch in query.chars().filter(|&ch| ch != ' ') {
            let Some(found) = folded[position..].find(ch) else {
                return Vec::new();
            };
            let start = position + found;
            position = start + ch.len_utf8();
            let range = original(start, position);
            if let Some(last) = ranges.last_mut().filter(|last| last.end >= range.start) {
                last.end = range.end;
            } else {
                ranges.push(range);
            }
        }
    }
    ranges
}

/// Splits a label into matched and unmatched slices. Invalid ranges are ignored.
#[must_use]
pub fn match_segments<'a>(text: &'a str, ranges: &[MatchRange]) -> Vec<MatchSegment<'a>> {
    let mut segments = Vec::new();
    let mut position = 0;
    for range in ranges {
        if range.start < position || range.is_empty() {
            continue;
        }
        let Some(matched) = text.get(range.clone()) else {
            continue;
        };
        if range.start > position {
            segments.push(MatchSegment {
                text: &text[position..range.start],
                matched: false,
            });
        }
        segments.push(MatchSegment {
            text: matched,
            matched: true,
        });
        position = range.end;
    }
    if position < text.len() || segments.is_empty() {
        segments.push(MatchSegment {
            text: &text[position..],
            matched: false,
        });
    }
    segments
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "search")))]
mod tests {
    use super::*;

    #[test]
    fn matches_keep_original_graphemes_and_prefer_word_boundaries() {
        let text = "xCafe Cafe\u{301} 🐈";
        let ranges = match_ranges(text, "CAFÉ 🐈", MatchMode::Fuzzy);
        assert_eq!(match_segments(text, &ranges)[1].text, "Cafe\u{301} 🐈");
        assert_eq!(
            match_ranges("scat cat", "cat", MatchMode::Fuzzy),
            vec![5..8]
        );
        assert_eq!(match_ranges(" 🐈", "🐈", MatchMode::StartsWith), vec![1..5]);
        assert_eq!(
            match_ranges("Émilie", "e i", MatchMode::Fuzzy),
            vec![0..2, 3..4]
        );
    }
}
