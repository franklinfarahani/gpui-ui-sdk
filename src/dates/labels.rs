use super::utility::{DateFormat, DateLabelStyle};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::OnceLock};
use time::Date;

#[derive(Deserialize)]
pub(super) struct Labels {
    digits: String,
    pub months: [[String; 12]; 3],
    pub days: [[String; 7]; 3],
    styles: [Style; 4],
}

#[derive(Deserialize)]
struct Style {
    names: [String; 12],
    weekday: Vec<String>,
    patterns: [Vec<Part>; 4],
}

#[derive(Deserialize)]
enum Part {
    Literal(String),
    Start(Field),
    End(Field),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Field {
    Year,
    Month,
    Day,
    PaddedDay,
    PaddedMonth,
    NumericMonth,
    ShortWeekday,
    Weekday,
}

pub(super) fn labels(locale: &str) -> &'static Labels {
    static DATA: OnceLock<BTreeMap<String, Labels>> = OnceLock::new();
    let data = DATA.get_or_init(|| {
        serde_json::from_str(include_str!("labels.json")).expect("valid date label patterns")
    });
    let locale = locale.to_ascii_lowercase();
    let base = locale.split("-u-").next().unwrap_or_default();
    data.get(base)
        .or_else(|| data.get(base.split('-').next().unwrap_or_default()))
        .unwrap_or(&data["en"])
}

pub(super) fn render(
    start: Date,
    end: Option<Date>,
    locale: &str,
    style: DateLabelStyle,
) -> String {
    use DateLabelStyle::*;
    let labels = labels(locale);
    let index = match style {
        Full => 0,
        Long => 1,
        Medium => 2,
        MonthYear => 3,
        Day | Month | Year => unreachable!("numeric labels use individual fields"),
    };
    let style = &labels.styles[index];
    let pattern = match end {
        None => 0,
        Some(end) if start.year() != end.year() => 3,
        Some(end) if start.month() != end.month() => 2,
        Some(_) => 1,
    };
    let offset = DateFormat::for_locale(locale).year_offset();
    let numeric = |text: String| {
        if locale.contains("-nu-latn") || labels.digits == "0123456789" {
            return text;
        }
        text.chars()
            .map(|ch| {
                ch.to_digit(10)
                    .and_then(|i| labels.digits.chars().nth(i as usize))
                    .unwrap_or(ch)
            })
            .collect()
    };
    let mut result = String::new();
    for part in &style.patterns[pattern] {
        let (date, field) = match part {
            Part::Literal(text) => {
                result.push_str(text);
                continue;
            }
            Part::Start(field) => (start, field),
            Part::End(field) => (end.unwrap_or(start), field),
        };
        match field {
            Field::NumericMonth => result.push_str(&numeric(u8::from(date.month()).to_string())),
            Field::PaddedMonth => {
                result.push_str(&numeric(format!("{:02}", u8::from(date.month()))))
            }
            Field::ShortWeekday => result
                .push_str(&labels.days[1][usize::from(date.weekday().number_days_from_sunday())]),
            Field::Year => result.push_str(&numeric((date.year() + offset).to_string())),
            Field::Month => result.push_str(&style.names[usize::from(u8::from(date.month()) - 1)]),
            Field::Day => result.push_str(&numeric(date.day().to_string())),
            Field::PaddedDay => result.push_str(&numeric(format!("{:02}", date.day()))),
            Field::Weekday => result
                .push_str(&style.weekday[usize::from(date.weekday().number_days_from_sunday())]),
        }
    }
    result
}
