use super::user_locale;
use serde::Deserialize;
use std::{collections::HashMap, sync::OnceLock};
use unicode_normalization::UnicodeNormalization;

#[derive(Deserialize)]
struct FoldData {
    base: HashMap<char, char>,
    differences: Vec<HashMap<char, char>>,
    locales: HashMap<String, usize>,
}

pub(crate) struct Folder {
    base: &'static HashMap<char, char>,
    differences: Option<&'static HashMap<char, char>>,
}

impl Folder {
    pub(super) fn new(locale: Option<&str>) -> Self {
        static DATA: OnceLock<FoldData> = OnceLock::new();
        let data = DATA.get_or_init(|| {
            serde_json::from_str(include_str!("folding.json"))
                .expect("the generated ICU search fold data is valid")
        });
        let tag = locale.unwrap_or("en").to_ascii_lowercase();
        let mut parent = tag.as_str();
        let differences = loop {
            if let Some(index) = data.locales.get(parent) {
                break data.differences.get(*index);
            }
            let Some((prefix, _)) = parent.rsplit_once('-') else {
                break None;
            };
            parent = prefix;
        };
        Self {
            base: &data.base,
            differences,
        }
    }

    pub(crate) fn user() -> Self {
        Self::new(user_locale().as_deref())
    }

    pub(crate) fn fold(&self, text: &str) -> String {
        let uses_default_ascii = self
            .differences
            .is_none_or(|table| !table.contains_key(&'I'));
        if uses_default_ascii && text.is_ascii() {
            return text.to_ascii_lowercase();
        }
        // Native range mapping uses grapheme boundaries. Normalize equivalent
        // spellings before consulting ICU's per-character folding table.
        text.nfc()
            .map(|ch| {
                self.differences
                    .and_then(|map| map.get(&ch))
                    .or_else(|| self.base.get(&ch))
                    .copied()
                    .unwrap_or(ch)
            })
            .collect()
    }
}

pub(crate) fn fold_text(text: &str) -> String {
    Folder::user().fold(text)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "text")))]
mod tests {
    use super::*;

    #[test]
    fn english_folding_matches_icu_case_and_accents() {
        let folder = Folder::new(Some("en"));
        for (original, expected) in [
            ("Łódź", "lodz"),
            ("Smørrebrød", "smorrebrod"),
            ("Crème Brûlée", "creme brulee"),
            ("İstanbul", "istanbul"),
            ("Ångström", "angstrom"),
            ("naïve 🍐 pear", "naive 🍐 pear"),
        ] {
            let folded = folder.fold(original);
            assert_eq!(folded, expected);
            assert_eq!(
                folded.encode_utf16().count(),
                original.encode_utf16().count()
            );
        }
    }

    #[test]
    fn swedish_and_turkish_folding_follow_their_search_collations() {
        let english = Folder::new(Some("en"));
        let swedish = Folder::new(Some("sv-SE"));
        let turkish = Folder::new(Some("tr"));
        assert_eq!(english.fold("Älmhult"), "almhult");
        assert_eq!(swedish.fold("Älmhult"), "älmhult");
        assert_eq!(swedish.fold("A\u{308}lmhult"), "älmhult");
        assert_eq!(english.fold("ISPARTA"), "isparta");
        assert_eq!(turkish.fold("ISPARTA"), "ısparta");
    }
}
