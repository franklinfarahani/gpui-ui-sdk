use super::normalize;

/// Scores exact, prefix, word-start, substring, and subsequence matches in
/// that order. Empty queries score 1. Matching uses Unicode lowercase and
/// common Latin accent folding. Locale-specific collation is outside this scorer.
#[must_use]
#[doc(alias = "fuzzyScore")]
pub fn fuzzy_score(text: &str, query: &str) -> f64 {
    score_folded(&normalize(text), &normalize(query))
}

fn starts_word(text: &str, index: usize) -> bool {
    index == 0 || b" -_/.:,()[]@#".contains(&text.as_bytes()[index - 1])
}

pub(crate) fn score_folded(text: &str, needle: &str) -> f64 {
    if needle.is_empty() || text == needle {
        return 1.0;
    }
    if let Some(index) = text.find(needle) {
        let base = if index == 0 {
            0.9
        } else if text
            .char_indices()
            .skip_while(|&(offset, _)| offset < index)
            .any(|(offset, _)| starts_word(text, offset) && text[offset..].starts_with(needle))
        {
            0.75
        } else {
            0.6
        };
        return base
            + 0.09 * needle.encode_utf16().count() as f64 / text.encode_utf16().count() as f64;
    }

    let mut position = 0;
    let mut previous_end = None;
    let mut bonus = 0;
    let mut count = 0;
    for character in needle.chars().filter(|&character| character != ' ') {
        let Some(relative) = text[position..].find(character) else {
            return 0.0;
        };
        let found = position + relative;
        bonus += usize::from(starts_word(text, found)) + usize::from(previous_end == Some(found));
        position = found + character.len_utf8();
        previous_end = Some(position);
        count += 1;
    }
    0.1 + 0.4 * bonus as f64 / (2 * count) as f64
}
