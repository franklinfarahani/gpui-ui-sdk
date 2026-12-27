use super::folding::Folder;
use unicode_segmentation::UnicodeSegmentation;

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
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchRange {
    /// Inclusive start byte offset.
    pub start: usize,
    /// Exclusive end byte offset.
    pub end: usize,
}

/// A slice of a label and its highlighting state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchSegment<'a> {
    /// Original text.
    pub text: &'a str,
    /// Whether this slice matched the query.
    pub r#match: bool,
}

/// Finds matches on grapheme boundaries in the original label.
#[must_use]
#[doc(alias = "matchRanges")]
pub fn match_ranges(text: &str, query: &str, mode: MatchMode) -> Vec<MatchRange> {
    let folder = Folder::user();
    match_ranges_with_folder(text, query, mode, &folder)
}

fn match_ranges_with_folder(
    text: &str,
    query: &str,
    mode: MatchMode,
    folder: &Folder,
) -> Vec<MatchRange> {
    let query = folder.fold(query.trim());
    if query.is_empty() || mode == MatchMode::Unfiltered {
        return Vec::new();
    }

    let folded = folder.fold(text);
    let mut offsets = Vec::new();
    let mut original = |start: usize, end: usize| {
        if offsets.is_empty() {
            offsets = grapheme_offsets(text, folder);
        }
        MatchRange {
            start: offsets[start].start,
            end: offsets[end - 1].end,
        }
    };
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

fn grapheme_offsets(text: &str, folder: &Folder) -> Vec<std::ops::Range<usize>> {
    let mut offsets = Vec::with_capacity(text.len());
    for (start, grapheme) in text.grapheme_indices(true) {
        let folded_len = folder.fold(grapheme).len();
        offsets.extend(std::iter::repeat_n(
            start..start + grapheme.len(),
            folded_len,
        ));
    }
    offsets
}

/// Splits a label into matched and unmatched slices. Invalid ranges are ignored.
#[must_use]
#[doc(alias = "matchSegments")]
pub fn match_segments<'a>(text: &'a str, ranges: &[MatchRange]) -> Vec<MatchSegment<'a>> {
    let mut segments = Vec::new();
    let mut position = 0;
    for range in ranges {
        if range.start < position || range.start >= range.end {
            continue;
        }
        let Some(matched) = text.get(range.start..range.end) else {
            continue;
        };
        if range.start > position {
            segments.push(MatchSegment {
                text: &text[position..range.start],
                r#match: false,
            });
        }
        segments.push(MatchSegment {
            text: matched,
            r#match: true,
        });
        position = range.end;
    }
    if position < text.len() || segments.is_empty() {
        segments.push(MatchSegment {
            text: &text[position..],
            r#match: false,
        });
    }
    segments
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "text")))]
mod tests {
    use super::*;

    fn ranges(text: &str, query: &str, mode: MatchMode) -> Vec<(usize, usize)> {
        match_ranges(text, query, mode)
            .into_iter()
            .map(|range| (range.start, range.end))
            .collect()
    }

    #[test]
    fn matches_keep_original_graphemes_and_prefer_word_boundaries() {
        let text = "xCafe Cafe\u{301} 🐈";
        let matched_ranges = match_ranges(text, "CAFÉ 🐈", MatchMode::Fuzzy);
        assert_eq!(
            match_segments(text, &matched_ranges)[1].text,
            "Cafe\u{301} 🐈"
        );
        assert_eq!(ranges("scat cat", "cat", MatchMode::Fuzzy), vec![(5, 8)]);
        assert_eq!(ranges(" 🐈", "🐈", MatchMode::StartsWith), vec![(1, 5)]);
        assert_eq!(
            ranges("Émilie", "e i", MatchMode::Fuzzy),
            vec![(0, 2), (3, 4)]
        );
    }

    #[test]
    fn contains_marks_original_utf8_slices() {
        let text = "Crème brûlée";
        let marked = match_ranges(text, "brule", MatchMode::Contains);
        assert_eq!(ranges(text, "brule", MatchMode::Contains), [(7, 14)]);
        let segments = match_segments(text, &marked);
        assert_eq!(
            segments
                .iter()
                .map(|segment| segment.text)
                .collect::<Vec<_>>(),
            ["Crème ", "brûlé", "e"]
        );
        assert_eq!(
            segments
                .iter()
                .map(|segment| segment.r#match)
                .collect::<Vec<_>>(),
            [false, true, false]
        );
    }

    #[test]
    fn starts_with_marks_the_prefix_past_leading_space() {
        assert_eq!(ranges("Apple", "ap", MatchMode::StartsWith), [(0, 2)]);
        assert_eq!(ranges("\n  Apple", "ap", MatchMode::StartsWith), [(3, 5)]);
        assert!(ranges("Pineapple", "ap", MatchMode::StartsWith).is_empty());
    }

    #[test]
    fn fuzzy_ranges_prefer_word_starts_then_merge_adjacent_letters() {
        assert_eq!(ranges("Git push", "pu", MatchMode::Fuzzy), [(4, 6)]);
        assert_eq!(ranges("Git push", "gp", MatchMode::Fuzzy), [(0, 1), (4, 5)]);
        assert_eq!(
            ranges("Git push", "gits", MatchMode::Fuzzy),
            [(0, 3), (6, 7)]
        );
        assert!(ranges("Calendar", "xyz", MatchMode::Fuzzy).is_empty());
    }

    #[test]
    fn no_query_leaves_the_label_whole() {
        assert!(ranges("Apple", "  ", MatchMode::Contains).is_empty());
        assert_eq!(
            match_segments("Apple", &[]),
            [MatchSegment {
                text: "Apple",
                r#match: false
            }]
        );
    }

    #[test]
    fn fuzzy_scores_and_ranges_agree() {
        for (text, query) in [("Git push", "gp"), ("Settings", "set"), ("Łódź", "lodz")] {
            assert_eq!(
                super::super::fuzzy_score(text, query) > 0.0,
                !ranges(text, query, MatchMode::Fuzzy).is_empty()
            );
        }
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn matching_uses_the_native_user_locale() {
        const CHILD: &str = "UI_SDK_MATCH_USER_LOCALE_TEST_CHILD";
        if let Some(locale) = std::env::var_os(CHILD) {
            let locale = locale.to_str().unwrap();
            assert_eq!(crate::text::user_locale().as_deref(), Some(locale));
            let matched = |label, query, mode| !match_ranges(label, query, mode).is_empty();
            assert_eq!(
                matched("Älmhult", "alm", MatchMode::StartsWith),
                locale == "en"
            );
            assert!(matched("Älmhult", "älm", MatchMode::StartsWith));
            if locale == "en" {
                assert!(matched("Łódź", "lodz", MatchMode::Contains));
            }
            return;
        }
        let (_, module) = module_path!().split_once("::").unwrap();
        let test = format!("{module}::matching_uses_the_native_user_locale");
        for locale in ["en", "sv"] {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &test, "--nocapture"])
                .env(CHILD, locale)
                .env("LC_ALL", locale)
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(stdout.contains("running 1 test"), "{stdout}{stderr}");
            assert!(output.status.success(), "{stdout}{stderr}");
        }
    }

    #[test]
    fn matching_needs_no_window_or_event_loop() {
        assert!(crate::text::fuzzy_score("Settings", "set") > 0.);
        assert_eq!(ranges("Settings", "set", MatchMode::StartsWith), [(0, 3)]);
    }

    #[test]
    fn filters_and_marks_ten_thousand_localized_labels() {
        use crate::lists::{ListData, ListEntry, ListFilter, ListItem};

        // The filter and highlighter both resolve the process locale.
        #[cfg(not(target_family = "wasm"))]
        if std::env::var("LC_ALL").as_deref() != Ok("en") {
            let (_, module) = module_path!().split_once("::").unwrap();
            let test = format!("{module}::filters_and_marks_ten_thousand_localized_labels");
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", &test, "--nocapture"])
                .env("LC_ALL", "en")
                .output()
                .unwrap();
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stdout.contains("running 1 test") && output.status.success(),
                "{stdout}{stderr}"
            );
            return;
        }
        let words = [
            "Café",
            "Crème",
            "Zürich",
            "São Paulo",
            "Łódź",
            "Smørrebrød",
            "Ångström",
            "Málaga",
        ];
        let data: ListData = (0..10_000)
            .map(|i| {
                ListItem::new(
                    format!("item-{i}"),
                    format!("{} {i}", words[i % words.len()]),
                )
                .into()
            })
            .collect();
        let filter = ListFilter::Contains;
        drop(filter.filter(&data, "x"));
        let mut best = std::time::Duration::MAX;
        for _ in 0..5 {
            let start = web_time::Instant::now();
            let kept = filter.filter(&data, "lodz");
            let marked: Vec<_> = kept
                .iter()
                .map(|entry| {
                    let ListEntry::Item(item) = entry else {
                        panic!("flat data gained a group or separator")
                    };
                    (
                        &item.label,
                        match_ranges(&item.label, "lodz", MatchMode::Contains),
                    )
                })
                .collect();
            best = best.min(start.elapsed());
            assert_eq!(marked.len(), 1250);
            for (label, ranges) in marked {
                assert_eq!(ranges.len(), 1);
                assert_eq!(&label[ranges[0].start..ranges[0].end], "Łódź");
            }
        }
        eprintln!("Best of five filter and mark passes: {best:?}");
        // Compare optimized code with the upstream frame budget.
        if !cfg!(debug_assertions) {
            assert!(best < std::time::Duration::from_millis(16), "{best:?}");
        }
    }

    #[test]
    fn list_announcements_report_counts_loading_and_removals() {
        use crate::lists::{ListAnnouncement, describe_list};

        for (count, loading, expected) in [
            (3, false, "3 results"),
            (1, false, "1 result"),
            (0, false, "No results"),
            (0, true, "Loading"),
        ] {
            let update = ListAnnouncement::Results {
                count,
                query: "a".into(),
                loading,
            };
            assert_eq!(describe_list(&update).as_deref(), Some(expected));
        }
        let removed = ListAnnouncement::Removed {
            label: "Pear".into(),
        };
        assert_eq!(describe_list(&removed).as_deref(), Some("Pear removed"));
    }
}
