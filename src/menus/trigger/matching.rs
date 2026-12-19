use super::{HashMap, Range, SharedString, TriggerBoundary, TriggerDefinition, TriggerMatch};

fn normalized(ch: char) -> char {
    match ch {
        '＠' => '@',
        '＃' => '#',
        '／' => '/',
        '＋' => '+',
        '：' => ':',
        '［' => '[',
        _ => ch,
    }
}

pub(super) fn default_pattern(ch: char) -> bool {
    ch.is_alphanumeric()
        || unicode_normalization::char::is_combining_mark(ch)
        || matches!(ch, '_' | '-' | '.')
}

pub(super) fn accepts(query: &str, rule: &TriggerDefinition, pattern: fn(char) -> bool) -> bool {
    !query.starts_with(char::is_whitespace)
        && !query.contains('\n')
        && !query.contains("  ")
        && query.encode_utf16().count() <= rule.max_length
        && query.chars().all(|ch| {
            if ch == ' ' {
                rule.max_words != Some(1) && rule.max_words != Some(0)
            } else {
                pattern(normalized(ch))
            }
        })
        && rule
            .max_words
            .is_none_or(|max| query.trim_end_matches(' ').split(' ').count() <= max)
}

fn at_boundary(before: &str, offset: usize, boundary: TriggerBoundary) -> bool {
    boundary == TriggerBoundary::Anywhere
        || (before.is_empty() && offset == 0)
        || match boundary {
            TriggerBoundary::Start | TriggerBoundary::Anywhere => false,
            TriggerBoundary::Line => before.ends_with('\n'),
            TriggerBoundary::Word => before.chars().next_back().is_some_and(|ch| {
                ch.is_whitespace()
                    || matches!(normalized(ch), '(' | '[' | '{' | '"' | '\'' | '\u{fffc}')
            }),
        }
}

fn look_behind(rules: &[TriggerDefinition]) -> usize {
    rules
        .iter()
        .map(|rule| {
            rule.max_length
                .saturating_add(rule.marker.encode_utf16().count())
        })
        .max()
        .unwrap_or(0)
        .saturating_add(1)
}

pub(super) fn find(
    text: &str,
    caret: usize,
    offset: usize,
    rules: &[TriggerDefinition],
    patterns: &HashMap<SharedString, fn(char) -> bool>,
) -> Option<(usize, TriggerMatch)> {
    let before = text.get(..caret)?;
    let limit = look_behind(rules);
    let mut distance = 0;
    for (start, ch) in before.char_indices().rev() {
        distance += ch.len_utf16();
        if distance > limit {
            break;
        }
        for (id, rule) in rules.iter().enumerate() {
            if rule.marker.is_empty() {
                continue;
            }
            let mut suffix = before[start..].chars();
            if !rule.marker.chars().all(|ch| {
                suffix
                    .next()
                    .is_some_and(|next| normalized(next) == normalized(ch))
            }) {
                continue;
            }
            let query = suffix.as_str();
            let pattern = patterns
                .get(&rule.marker)
                .copied()
                .unwrap_or(default_pattern);
            if accepts(query, rule, pattern) && at_boundary(&before[..start], offset, rule.boundary)
            {
                return Some((
                    id,
                    TriggerMatch {
                        marker: rule.marker.clone(),
                        range: offset + start..offset + caret,
                        query: query.to_owned(),
                    },
                ));
            }
        }
        let ch = normalized(ch);
        if !rules.iter().any(|rule| {
            rule.marker.chars().any(|part| normalized(part) == ch)
                || (ch == ' ' && !matches!(rule.max_words, Some(0 | 1)))
                || patterns
                    .get(&rule.marker)
                    .copied()
                    .unwrap_or(default_pattern)(ch)
        }) {
            break;
        }
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Dismissed {
    pub rule: usize,
    pub range: Range<usize>,
    pub marker_len: usize,
}

impl Dismissed {
    pub(super) fn map_edit(mut self, edit: Range<usize>, inserted: usize) -> Option<Self> {
        let removed = edit.len();
        let shift = |position: usize| position.saturating_sub(removed).saturating_add(inserted);
        let marker_end = self.range.start + self.marker_len;
        if edit.end <= self.range.start {
            self.range = shift(self.range.start)..shift(self.range.end);
        } else if edit.start < marker_end {
            return None;
        } else if edit.start <= self.range.end {
            self.range.end = if inserted >= removed {
                self.range.end.saturating_add(inserted - removed)
            } else {
                self.range
                    .end
                    .saturating_sub(removed - inserted)
                    .max(marker_end)
            };
        }
        Some(self)
    }
}

pub(super) fn snapshot_edit(old: &str, new: &str) -> (Range<usize>, usize) {
    let prefix = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .map(|(ch, _)| ch.len_utf8())
        .sum::<usize>();
    let suffix = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(ch, _)| ch.len_utf8())
        .sum::<usize>();
    (prefix..old.len() - suffix, new.len() - suffix - prefix)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "menus")))]
mod tests {
    use super::*;

    fn rule(marker: &str) -> TriggerDefinition {
        TriggerDefinition::new(marker.to_owned(), vec![])
    }

    fn summary(text: &str, rules: &[TriggerDefinition], offset: usize) -> Option<String> {
        find(text, text.len(), offset, rules, &HashMap::new()).map(|(_, m)| {
            format!(
                "{}{}@{}",
                m.marker,
                m.query,
                text[..m.range.start - offset].encode_utf16().count() + offset
            )
        })
    }

    #[test]
    fn trigger_match_accepts_reference_words() {
        for (text, expected) in [
            ("@", "@@0"),
            ("@al", "@al@0"),
            ("hi @al", "@al@3"),
            ("hi @José", "@José@3"),
            ("hi @山田", "@山田@3"),
            ("@mañana", "@mañana@0"),
            ("(@al", "@al@1"),
            ("[@al", "@al@1"),
            ("\"@al", "@al@1"),
            ("\u{fffc}@al", "@al@1"),
            ("line\n@al", "@al@5"),
            ("a.b-c_d @x.y-z_w", "@x.y-z_w@8"),
        ] {
            assert_eq!(summary(text, &[rule("@")], 0).as_deref(), Some(expected));
        }
    }

    #[test]
    fn trigger_match_rejects_reference_words() {
        for text in ["mail@al", "@ al", "@al ", "@al\n", "@a!b", "hello", ""] {
            assert_eq!(summary(text, &[rule("@")], 0), None, "{text:?}");
        }
    }

    #[test]
    fn trigger_match_boundaries() {
        let mut command = rule("/");
        command.boundary = TriggerBoundary::Start;
        for (text, expected) in [("/mod", Some("/mod@0")), (" /mod", None), ("a /mod", None)] {
            assert_eq!(
                summary(text, std::slice::from_ref(&command), 0).as_deref(),
                expected
            );
        }
        command.boundary = TriggerBoundary::Line;
        assert_eq!(
            summary("one\n/x", std::slice::from_ref(&command), 0).as_deref(),
            Some("/x@4")
        );
        assert_eq!(summary("one /x", &[command], 0), None);
        let mut mention = rule("@");
        mention.boundary = TriggerBoundary::Anywhere;
        assert_eq!(summary("mail@al", &[mention], 0).as_deref(), Some("@al@4"));
        assert!(at_boundary("a ", 0, TriggerBoundary::Word));
        assert!(!at_boundary("a", 0, TriggerBoundary::Word));
    }

    #[test]
    fn trigger_match_phrases_and_lengths() {
        let mut mention = rule("@");
        mention.max_words = None;
        for (text, expected) in [
            ("@next wed", Some("@next wed@0")),
            ("@next ", Some("@next @0")),
            ("@a  b", None),
        ] {
            assert_eq!(
                summary(text, std::slice::from_ref(&mention), 0).as_deref(),
                expected
            );
        }
        mention.max_words = Some(2);
        for (text, expected) in [
            ("@a b", Some("@a b@0")),
            ("@a b ", Some("@a b @0")),
            ("@a b c", None),
        ] {
            assert_eq!(
                summary(text, std::slice::from_ref(&mention), 0).as_deref(),
                expected
            );
        }
        mention.max_length = 3;
        assert_eq!(summary("@abcd", std::slice::from_ref(&mention), 0), None);
        assert_eq!(summary("@abc", &[mention], 0).as_deref(), Some("@abc@0"));
        assert!(accepts("", &rule("@"), default_pattern));
        let mut long = rule("[[");
        long.max_length = 80;
        assert_eq!(look_behind(&[rule("@"), long]), 83);
    }

    #[test]
    fn trigger_match_literal_markers_and_stateless_patterns() {
        for (text, marker, expected) in [
            ("see [[Page", "[[", "[[Page@4"),
            ("x ]a", "]", "]a@2"),
            ("x .*a", ".*", ".*a@2"),
        ] {
            assert_eq!(summary(text, &[rule(marker)], 0).as_deref(), Some(expected));
        }
        let lower = |ch: char| ch.is_ascii_lowercase();
        let patterns = HashMap::from([
            ("-".into(), lower as fn(char) -> bool),
            ("#".into(), lower as fn(char) -> bool),
        ]);
        assert_eq!(
            find("x -a", 4, 0, &[rule("-")], &patterns).unwrap().1.range,
            2..4
        );
        for _ in 0..2 {
            let matched = find("#abc", 4, 0, &[rule("#")], &patterns).unwrap().1;
            assert_eq!((matched.range, matched.query.as_str()), (0..4, "abc"));
        }
        assert!(find("#ab2", 4, 0, &[rule("#")], &patterns).is_none());
    }

    #[test]
    fn trigger_match_offsets_normalization_and_rule_index() {
        let mention = rule("@");
        let rules = std::slice::from_ref(&mention);
        assert_eq!(summary(" @al", rules, 10).as_deref(), Some("@al@11"));
        assert_eq!(summary("@al", rules, 10), None);
        assert_eq!(summary("@al\u{fffc}b", rules, 0), None);
        assert_eq!(summary("＠al", rules, 0).as_deref(), Some("@al@0"));
        assert_eq!(summary("x ／m", &[rule("/")], 0).as_deref(), Some("/m@2"));
        assert_eq!("＠＃／".chars().map(normalized).collect::<String>(), "@#/");
        assert_eq!(
            find("hi /x", 5, 0, &[mention, rule("/")], &HashMap::new())
                .unwrap()
                .0,
            1
        );
        assert_eq!(summary("😀 @a", &[rule("@")], 0).as_deref(), Some("@a@3"));
    }

    #[test]
    fn trigger_match_maps_dismissed_edits() {
        let dismissed = Dismissed {
            rule: 0,
            range: 3..6,
            marker_len: 1,
        };
        for (edit, inserted, expected) in [
            (0..0, 2, Some(5..8)),
            (0..2, 0, Some(1..4)),
            (6..6, 3, Some(3..9)),
            (5..6, 0, Some(3..5)),
            (3..4, 0, None),
            (2..4, 1, None),
            (10..12, 5, Some(3..6)),
        ] {
            assert_eq!(
                dismissed.clone().map_edit(edit, inserted),
                expected.map(|range| Dismissed {
                    range,
                    ..dismissed.clone()
                })
            );
        }
    }

    #[test]
    fn trigger_match_random_edits_preserve_marker_bounds() {
        let mut seed = 7u64;
        let mut random = |max| {
            seed = (seed * 1103515245 + 12345) % (1 << 31);
            (seed * max / (1 << 31)) as usize
        };
        for _ in 0..2000 {
            let mut state = Dismissed {
                rule: 0,
                range: 5..9,
                marker_len: 1,
            };
            for _ in 0..10 {
                let start = random(20);
                let end = start + random(4);
                let Some(mapped) = state.map_edit(start..end, random(4)) else {
                    break;
                };
                assert!(mapped.range.end >= mapped.range.start + mapped.marker_len);
                state = mapped;
            }
        }
    }
}
