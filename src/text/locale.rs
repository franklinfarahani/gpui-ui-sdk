/// Canonicalizes casing and separators in a language tag or POSIX locale.
#[must_use]
#[doc(alias = "toLocale")]
pub fn to_locale(tag: &str) -> Option<String> {
    let tag = tag.split(['.', '@']).next()?.replace('_', "-");
    let mut parts = tag.split('-');
    let language = parts.next()?;
    if !matches!(language.len(), 2..=3 | 5..=8)
        || !language.bytes().all(|c| c.is_ascii_alphabetic())
    {
        return None;
    }
    let language = language.to_ascii_lowercase();
    let mut result = match language.as_str() {
        "iw" => "he",
        "in" => "id",
        "ji" => "yi",
        "mo" => "ro",
        _ => &language,
    }
    .to_owned();
    let mut parts = parts.peekable();
    let alpha = |s: &str| s.bytes().all(|c| c.is_ascii_alphabetic());
    if let Some(script) = parts.next_if(|s| s.len() == 4 && alpha(s)) {
        let mut script = script.to_ascii_lowercase();
        script[..1].make_ascii_uppercase();
        result.push('-');
        result.push_str(&script);
    }
    if let Some(region) = parts.next_if(|s| {
        (s.len() == 2 && alpha(s)) || (s.len() == 3 && s.bytes().all(|c| c.is_ascii_digit()))
    }) {
        result.push('-');
        result.push_str(&region.to_ascii_uppercase());
    }
    let mut variants = std::collections::HashSet::new();
    let mut extensions = std::collections::HashSet::new();
    let mut extension = false;
    let mut payload = false;
    let mut private = false;
    for part in parts {
        if part.is_empty() || part.len() > 8 || !part.bytes().all(|c| c.is_ascii_alphanumeric()) {
            return None;
        }
        let part = part.to_ascii_lowercase();
        if private {
            payload = true;
        } else if part.len() == 1 {
            if (extension && !payload) || !extensions.insert(part.clone()) {
                return None;
            }
            extension = true;
            private = part == "x";
            payload = false;
        } else if extension {
            payload = true;
        } else if !(part.len() >= 5 || (part.len() == 4 && part.as_bytes()[0].is_ascii_digit()))
            || !variants.insert(part.clone())
        {
            return None;
        }
        result.push('-');
        result.push_str(&part);
    }
    (!extension || payload).then_some(result)
}

/// Reads locale environment variables in native precedence order.
#[must_use]
#[doc(alias = "userLocale")]
pub fn user_locale() -> Option<String> {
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
pub fn locale_of<'a>(locale: Option<&'a str>, page_locale: Option<&'a str>) -> &'a str {
    locale.or(page_locale).unwrap_or("en-US")
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "text")))]
mod tests {
    use super::*;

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
