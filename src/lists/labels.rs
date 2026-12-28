//! Conjunction formatting from upstream `foundation/lists/listbox-value.ts`.

#[path = "label_patterns.rs"]
mod data;

use gpui::SharedString;

use crate::text::to_locale;

type MoreLabel<'a> = dyn Fn(usize) -> SharedString + 'a;

/// Joins labels with commas, or formats a conjunction when a visible limit is set.
/// A built-in English count uses the English list format even if no labels overflow.
pub(crate) fn join_labels(
    labels: &[SharedString],
    max: Option<usize>,
    more: Option<&MoreLabel<'_>>,
    locale: Option<&str>,
) -> SharedString {
    let mut shown = labels.iter().map(AsRef::<str>::as_ref).collect::<Vec<_>>();
    let Some(max) = max else {
        return shown.join(", ").into();
    };
    let overflow;
    if shown.len() > max {
        let count = shown.len() - max;
        overflow = more.map_or_else(|| format!("{count} more").into(), |make| make(count));
        shown.truncate(max);
        shown.push(&overflow);
    }
    let locale = more
        .and(locale)
        .and_then(to_locale)
        .unwrap_or_else(|| "en-US".to_owned())
        .to_ascii_lowercase();
    conjunction(&shown, &locale).into()
}

fn pattern(locale: &str) -> (&str, &[&'static str; 8]) {
    let mut tag = locale;
    loop {
        if let Ok(index) = data::LOCALES.binary_search_by_key(&tag, |(key, _)| key) {
            return (tag, &data::PATTERNS[data::LOCALES[index].1]);
        }
        let Some((base, _)) = tag.rsplit_once('-') else {
            break;
        };
        tag = base;
    }
    ("en", &data::PATTERNS[data::ENGLISH])
}

fn final_separator(separator: &'static str, locale: &str, last: &str) -> &'static str {
    let language = locale.split('-').next().unwrap_or(locale);
    if language == "es" && separator == " y " {
        // ICU matches ASCII i/hi here. Unicode lowercasing also turns İ into i + dot.
        let mut letters = last.bytes().map(|byte| byte.to_ascii_lowercase());
        let first = letters.next();
        if first == Some(b'i')
            || (first == Some(b'h')
                && letters.next() == Some(b'i')
                && !matches!(letters.next(), Some(b'a' | b'e')))
        {
            return " e ";
        }
    }
    if language == "he"
        && separator == " ו-"
        && last.chars().next().is_none_or(|first| {
            data::HEBREW
                .iter()
                .any(|&(start, end)| (start..=end).contains(&u32::from(first)))
        })
    {
        return " ו";
    }
    separator
}

fn conjunction(labels: &[&str], locale: &str) -> String {
    let (
        locale,
        [
            pair_prefix,
            pair,
            pair_suffix,
            prefix,
            start,
            middle,
            end,
            suffix,
        ],
    ) = pattern(locale);
    match labels {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [one, two] => {
            let join = final_separator(pair, locale, two);
            format!("{pair_prefix}{one}{join}{two}{pair_suffix}")
        }
        [first, second, rest @ .., last] => {
            let mut text = format!("{prefix}{first}{start}{second}");
            for label in rest {
                text.push_str(middle);
                text.push_str(label);
            }
            text.push_str(final_separator(end, locale, last));
            text.push_str(last);
            text.push_str(suffix);
            text
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "lists")))]
mod tests {
    use super::*;

    #[test]
    fn list_labels_use_a_conjunction_when_a_limit_is_supplied() {
        let labels = ["Apple", "Banana", "Orange", "Pear"].map(SharedString::from);
        let more = |count| format!("+{count}").into();
        assert_eq!(
            join_labels(&labels[..3], None, None, None),
            "Apple, Banana, Orange"
        );
        assert_eq!(
            join_labels(&labels, Some(2), None, Some("es")),
            "Apple, Banana, and 2 more"
        );
        assert_eq!(
            join_labels(&labels[..2], Some(2), None, None),
            "Apple and Banana"
        );
        assert_eq!(
            join_labels(&labels[..3], Some(1), Some(&more), None),
            "Apple and +2"
        );
    }

    #[test]
    fn localized_labels_join_the_custom_count_and_use_the_locale_without_overflow() {
        let labels = ["Apple", "Banana", "Pear"].map(SharedString::from);
        let more = |count| format!("{count} más").into();
        assert_eq!(
            join_labels(&labels, Some(2), Some(&more), Some("es")),
            "Apple, Banana y 1 más"
        );
        assert_eq!(
            join_labels(&labels, Some(3), Some(&more), Some("es-MX")),
            "Apple, Banana y Pear"
        );
        assert_eq!(
            join_labels(&labels, Some(0), Some(&more), Some("es")),
            "3 más"
        );
        assert_eq!(
            join_labels(&labels, None, Some(&more), Some("es")),
            "Apple, Banana, Pear"
        );
        assert_eq!(join_labels(&[], Some(0), Some(&more), Some("es")), "");
    }

    #[test]
    fn contextual_separator_checks_the_actual_first_letters_of_the_final_label() {
        let labels = ["Pan", "İzmir"].map(SharedString::from);
        let more = |count| format!("{count} más").into();
        assert_eq!(
            join_labels(&labels, Some(2), Some(&more), Some("es")),
            "Pan y İzmir"
        );
        assert_eq!(conjunction(&["Madrid", "Ibiza"], "es"), "Madrid e Ibiza");
        assert_eq!(conjunction(&["Pan", "HIELO"], "es"), "Pan y HIELO");
        assert_eq!(conjunction(&["x", "\u{05c8}"], "he"), "x ו-\u{05c8}");
        assert_eq!(conjunction(&["x", "\u{fb37}"], "he"), "x ו-\u{fb37}");
    }

    #[test]
    fn list_patterns_keep_regional_and_contextual_conjunctions() {
        assert_eq!(conjunction(&["A", "B", "C"], "en-gb"), "A, B and C");
        assert_eq!(conjunction(&["苹果", "梨", "葡萄"], "zh"), "苹果、梨和葡萄");
        assert_eq!(conjunction(&["Pan", "Higo"], "es"), "Pan e Higo");
        assert_eq!(conjunction(&["Pan", "Hielo"], "es"), "Pan y Hielo");
        assert_eq!(conjunction(&["יין", "לחם"], "he"), "יין ולחם");
        assert_eq!(conjunction(&["יין", "Bread"], "he"), "יין ו-Bread");
    }
}
