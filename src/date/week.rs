// The first day of the week for a locale. Rust has no `Intl.Locale#getWeekInfo`,
// so the table of CLDR's regions that covers engines without it covers every locale.

use super::intl::{default_locale, likely_region, parse_locale};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

// Regions whose week doesn't start on Monday, from CLDR's `weekData.firstDay`:
// https://github.com/unicode-org/cldr-json/blob/main/cldr-json/cldr-core/supplemental/weekData.json
const REGION_DAYS: [(u32, &str); 3] = [
    (
        0,
        "AG AS BD BR BS BT BW BZ CA CO DM DO ET GT GU HK HN ID IL IN IS JM JP KE KH KR LA MH MM MO MT MX MZ NI NP PA PE PH PK PR PT PY SA SG SV TH TT TW UM US VE VI WS YE ZA ZW",
    ),
    (5, "MV"),
    (6, "AF BH DJ DZ EG IQ IR JO KW LY OM QA SD SY"),
];

// The `-u-fw-` extension a tag can carry to pick the first day itself, like `en-US-u-fw-mon`.
const EXTENSION_DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

/// The day a week starts on in a locale, 0 for Sunday to 6 for Saturday, as
/// `Date#getDay` counts: 0 in the United States, 1 in most of Europe, 6 in much
/// of the Middle East. A tag's `-u-fw-` extension wins. Without a locale, the
/// runtime's own.
#[doc(alias = "firstDayOfWeek")]
pub fn first_day_of_week(locale: Option<&str>) -> u32 {
    static CACHE: OnceLock<Mutex<HashMap<String, u32>>> = OnceLock::new();
    let key = locale.unwrap_or_default().to_owned();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(day) = cache.lock().ok().and_then(|cache| cache.get(&key).copied()) {
        return day;
    }
    let day = resolve_first_day(locale);
    if let Ok(mut cache) = cache.lock() {
        cache.insert(key, day);
    }
    day
}

fn resolve_first_day(locale: Option<&str>) -> u32 {
    let Some(tag) = parse_locale(&locale.map_or_else(default_locale, str::to_owned)) else {
        return 1;
    };
    let subtags: Vec<&str> = tag.tag.split('-').collect();
    let extension = super::intl::unicode_keyword(&subtags, "fw");
    if let Some(day) = extension.and_then(|day| EXTENSION_DAYS.iter().position(|name| *name == day))
    {
        return day as u32;
    }
    let region = likely_region(&tag).unwrap_or_default();
    REGION_DAYS
        .iter()
        .find(|(_, regions)| regions.split(' ').any(|candidate| candidate == region))
        .map_or(1, |(day, _)| *day)
}
