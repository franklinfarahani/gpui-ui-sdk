use std::collections::{BTreeMap, BTreeSet};

#[path = "locale_aliases.rs"]
mod aliases;

fn lookup(table: &[(&str, &'static str)], value: &str) -> Option<&'static str> {
    table
        .binary_search_by_key(&value, |(key, _)| key)
        .ok()
        .map(|index| table[index].1)
}

fn alpha(value: &str) -> bool {
    value.bytes().all(|c| c.is_ascii_alphabetic())
}

fn base_tag(tag: &[&str], move_posix: bool) -> Option<String> {
    let (&language, rest) = tag.split_first()?;
    if !matches!(language.len(), 2..=3 | 5..=8) || !alpha(language) {
        return None;
    }
    let language = language.to_ascii_lowercase();
    let mut replacement = lookup(aliases::LANGUAGES, &language)
        .unwrap_or(&language)
        .split('-');
    let language = replacement.next()?;
    let mut rest = rest.iter().copied().peekable();
    let script = rest.next_if(|s| s.len() == 4 && alpha(s));
    let region = rest.next_if(|s| {
        (s.len() == 2 && alpha(s)) || (s.len() == 3 && s.bytes().all(|c| c.is_ascii_digit()))
    });
    let mut variants = BTreeSet::new();
    for variant in rest {
        if !(variant.len() >= 5 || (variant.len() == 4 && variant.as_bytes()[0].is_ascii_digit()))
            || !variants.insert(variant)
        {
            return None;
        }
    }
    if move_posix {
        variants.remove("posix");
    }
    let language = match language {
        "aa" if variants.contains("saaho") => "ssy",
        "art" if variants.contains("lojban") => "jbo",
        "cel" if variants.remove("gaulish") => "xtg",
        "hy" if variants.contains("arevmda") => "hyw",
        "no" if variants.contains("bokmal") => "nb",
        "no" if variants.contains("nynorsk") => "nn",
        "zh" => {
            variants.remove("guoyu");
            if variants.contains("hakka") {
                "hak"
            } else if variants.contains("xiang") {
                "hsn"
            } else {
                "zh"
            }
        }
        other => other,
    };
    variants.retain(|variant| {
        !matches!(
            *variant,
            "arevela" | "arevmda" | "bokmal" | "hakka" | "lojban" | "nynorsk" | "saaho" | "xiang"
        )
    });
    let mut result = language.to_owned();
    let replacement = replacement.next();
    if let Some(script) = script.or(replacement.filter(|s| s.len() == 4)) {
        let mut script = script.to_ascii_lowercase();
        script[..1].make_ascii_uppercase();
        result.push('-');
        result.push_str(if script == "Qaai" { "Zinh" } else { &script });
    }
    if let Some(region) = region.or(replacement.filter(|s| s.len() != 4)) {
        let region = region.to_ascii_uppercase();
        let fallback = lookup(aliases::REGIONS, &region).unwrap_or(&region);
        let preferred = if fallback == region {
            fallback
        } else {
            let key = format!("{language}-{region}");
            lookup(aliases::LANGUAGE_REGIONS, &key).unwrap_or(fallback)
        };
        result.push('-');
        result.push_str(preferred);
    }
    let preferred_japanese = variants.contains("heploc") && variants.contains("hepburn");
    let mut variants: BTreeSet<_> = variants
        .into_iter()
        .map(|variant| match variant {
            "heploc" => "alalc97",
            "polytoni" => "polyton",
            other => other,
        })
        .collect();
    // The preferred form of the Japanese Latin transliteration replaces both variants.
    if preferred_japanese {
        variants.remove("hepburn");
    }
    for variant in variants {
        result.push('-');
        result.push_str(variant);
    }
    Some(result)
}

fn unicode_extension(parts: &[&str], posix: bool) -> Option<String> {
    let mut parts = parts.iter().copied().peekable();
    let mut attributes = BTreeSet::new();
    while let Some(attribute) = parts.next_if(|s| s.len() > 2) {
        attributes.insert(attribute);
    }
    let mut keys = BTreeMap::new();
    while let Some(key) = parts.next() {
        if !key.as_bytes()[1].is_ascii_alphabetic() {
            return None;
        }
        let mut values = Vec::new();
        while let Some(value) = parts.next_if(|s| s.len() > 2) {
            values.push(value);
        }
        keys.entry(key).or_insert_with(|| {
            let value = values.join("-");
            match (key, value.as_str()) {
                (_, "true" | "yes") => String::new(),
                ("ca", "islamicc") => "islamic-civil".into(),
                ("ca", "ethiopic-amete-alem") => "ethioaa".into(),
                ("ks", "primary") => "level1".into(),
                ("ks", "tertiary") => "level3".into(),
                ("ms", "imperial") => "uksystem".into(),
                ("tz", "gmt0") => "gmt".into(),
                ("tz", "usnavajo") => "usden".into(),
                _ => value,
            }
        });
    }
    if posix {
        keys.entry("va").or_insert_with(|| "posix".into());
    }
    let mut extension = attributes.into_iter().collect::<Vec<_>>().join("-");
    for (key, value) in keys {
        if !extension.is_empty() {
            extension.push('-');
        }
        extension.push_str(key);
        if !value.is_empty() {
            extension.push('-');
            extension.push_str(&value);
        }
    }
    Some(extension)
}

fn transformed_extension(parts: &[&str]) -> Option<String> {
    let is_key = |s: &str| {
        s.len() == 2 && s.as_bytes()[0].is_ascii_alphabetic() && s.as_bytes()[1].is_ascii_digit()
    };
    let start = parts.iter().position(|s| is_key(s)).unwrap_or(parts.len());
    let mut fields = parts[start..].iter().copied().peekable();
    let mut keys = Vec::new();
    while let Some(key) = fields.next() {
        let mut values = Vec::new();
        while let Some(value) = fields.next_if(|s| s.len() >= 3) {
            values.push(value);
        }
        if !is_key(key) || values.is_empty() {
            return None;
        }
        keys.push((key, values));
    }
    keys.sort_unstable();
    let language = if start == 0 {
        String::new()
    } else {
        base_tag(&parts[..start], false)?.to_ascii_lowercase()
    };
    let mut extension = language;
    for (key, values) in keys {
        if !extension.is_empty() {
            extension.push('-');
        }
        extension.push_str(key);
        extension.push('-');
        let value = values.join("-");
        extension.push_str(match (key, value.as_str()) {
            ("m0", "names") => "prprname",
            _ => &value,
        });
    }
    Some(extension)
}

/// Canonicalizes a language tag or POSIX locale using Unicode locale identifier syntax.
#[must_use]
#[doc(alias = "toLocale")]
pub fn to_locale(tag: &str) -> Option<String> {
    let tag = tag
        .split(['.', '@'])
        .next()?
        .replace('_', "-")
        .to_ascii_lowercase();
    let parts: Vec<_> = tag.split('-').collect();
    if parts
        .iter()
        .any(|s| !(1..=8).contains(&s.len()) || !s.bytes().all(|c| c.is_ascii_alphanumeric()))
    {
        return None;
    }
    let start = parts
        .iter()
        .position(|s| s.len() == 1)
        .unwrap_or(parts.len());
    let posix = parts[..start].iter().skip(1).any(|&part| part == "posix");
    let mut result = base_tag(&parts[..start], posix)?;
    let mut extensions = BTreeMap::new();
    let rest = &parts[start..];
    let mut private = None;
    let mut index = 0;
    while index < rest.len() {
        let key = rest[index];
        let payload = &rest[index + 1..];
        if key == "x" {
            if payload.is_empty() {
                return None;
            }
            private = Some(payload.join("-"));
            break;
        }
        let len = payload
            .iter()
            .position(|s| s.len() == 1)
            .unwrap_or(payload.len());
        if len == 0 {
            return None;
        }
        let parts = &payload[..len];
        let value = match key {
            "u" => unicode_extension(parts, posix)?,
            "t" => transformed_extension(parts)?,
            _ => parts.join("-"),
        };
        if extensions.insert(key, value).is_some() {
            return None;
        }
        index += len + 1;
    }
    if posix {
        extensions.entry("u").or_insert_with(|| "va-posix".into());
    }
    for (key, value) in extensions {
        result.push('-');
        result.push_str(key);
        result.push('-');
        result.push_str(&value);
    }
    if let Some(private) = private {
        result.push_str("-x-");
        result.push_str(&private);
    }
    Some(result)
}

/// Reads the browser's preferred language or the native locale environment.
#[must_use]
#[doc(alias = "userLocale")]
pub fn user_locale() -> Option<String> {
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        let navigator = web_sys::window()?.navigator();
        let language = navigator
            .languages()
            .get(0)
            .as_string()
            .or_else(|| navigator.language())?;
        to_locale(&language)
    }
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .into_iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty())
        .and_then(|value| to_locale(&value))
}

/// Resolves an inherited page or window locale against the user's locale.
#[doc(alias = "pageLocale")]
pub fn page_locale(inherited: Option<&str>) -> Option<String> {
    resolve_page_locale(inherited, user_locale)
}

fn resolve_page_locale(
    inherited: Option<&str>,
    user: impl FnOnce() -> Option<String>,
) -> Option<String> {
    inherited.and_then(to_locale).or_else(user)
}

/// Resolves a component's locale, falling back to US English.
#[must_use]
pub(crate) fn locale_of<'a>(locale: Option<&'a str>, page_locale: Option<&'a str>) -> &'a str {
    locale.or(page_locale).unwrap_or("en-US")
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "text")))]
mod tests {
    use super::*;

    #[test]
    fn locale_canonicalizes_compound_and_posix_variants() {
        for (input, expected) in [
            ("aa-Latn-ET-saaho", "ssy-Latn-ET"),
            ("art-lojban-1996", "jbo-1996"),
            ("cel-Latn-GB-gaulish", "xtg-Latn-GB"),
            ("hy-Latn-AM-arevmda", "hyw-Latn-AM"),
            ("no-bokmal-nynorsk", "nb"),
            ("zh-guoyu-hakka-xiang", "hak"),
            ("en-gaulish", "en-gaulish"),
            ("en-posix-a-foo-x-posix", "en-a-foo-u-va-posix-x-posix"),
            ("en-posix-u-va-foo-ca-gregory", "en-u-ca-gregory-va-foo"),
            ("en-posix-u-zz-foo", "en-u-va-posix-zz-foo"),
            ("en-u-tz-usnavajo", "en-u-tz-usden"),
            ("en-u-tz-gmt0", "en-u-tz-gmt"),
        ] {
            assert_eq!(to_locale(input).as_deref(), Some(expected), "{input}");
        }
    }

    #[test]
    fn canonicalizes_aliases_variants_and_extensions() {
        for (input, expected) in [
            ("en-BU", "en-MM"),
            ("hy-SU", "hy-AM"),
            ("sh-Cyrl", "sr-Cyrl"),
            ("cnr", "sr-ME"),
            ("en-Qaai", "en-Zinh"),
            ("sl-rozaj-biske", "sl-biske-rozaj"),
            ("ja-Latn-hepburn-heploc", "ja-Latn-alalc97"),
            ("en-u-nu-latn-ca-gregory", "en-u-ca-gregory-nu-latn"),
            (
                "en-u-foo-foo-kn-true-ca-islamicc",
                "en-u-foo-ca-islamic-civil-kn",
            ),
            ("en-u-nu-latn-nu-arab", "en-u-nu-latn"),
            (
                "en-t-en-US-m0-names-h0-hybrid",
                "en-t-en-us-h0-hybrid-m0-prprname",
            ),
            ("en-u-ca-gregory-a-zz-x-Z-U", "en-a-zz-u-ca-gregory-x-z-u"),
        ] {
            assert_eq!(to_locale(input).as_deref(), Some(expected), "{input}");
        }
        for input in [
            "en-u",
            "en-u-00",
            "en-t-m0",
            "en-a-foo-a-bar",
            "en-x",
            "sl-biske-biske",
        ] {
            assert_eq!(to_locale(input), None, "{input}");
        }
    }

    #[test]
    fn locale_canonicalization_and_page_precedence() {
        for (input, expected) in [
            ("en-US", "en-US"),
            ("de", "de"),
            ("EN-us", "en-US"),
            ("en_US", "en-US"),
            ("en-US@posix", "en-US"),
            ("de_DE.UTF-8@euro", "de-DE"),
        ] {
            assert_eq!(to_locale(input).as_deref(), Some(expected));
        }
        assert_eq!(to_locale("not a tag"), None);
        assert_eq!(to_locale("not a locale!"), None);
        assert_eq!(to_locale(""), None);
        let user = || to_locale("fr_FR");
        assert_eq!(
            resolve_page_locale(Some("??"), user).as_deref(),
            Some("fr-FR")
        );
        assert_eq!(
            resolve_page_locale(Some("en_US"), user).as_deref(),
            Some("en-US")
        );
        assert_eq!(locale_of(Some("de"), Some("fr-FR")), "de");
        assert_eq!(locale_of(None, Some("fr-FR")), "fr-FR");
        assert_eq!(locale_of(None, None), "en-US");
    }
}
