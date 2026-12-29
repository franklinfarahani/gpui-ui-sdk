// Adapted from UI SDK's examples/behaviors/react/date-*.tsx (Apache-2.0).
use crate::shared::{calendar, log, styles};
use gpui::{App, Context, Div, Entity, Render, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    button::Button,
    calendar::{CalendarOptions, CalendarValue},
    checkbox::{Checkbox, CheckboxIndicator},
    date::*,
    field::{Field, FieldDescription, FieldLabel},
    input::Input,
    select::{Select, SelectContent, SelectItem, SelectTrigger},
};

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Example {
    Values,
    Days,
    Months,
    Grid,
    Sizes,
    Locale,
    Today,
    Parse,
}

const DAY: &str = "2026-10-16";
const LOCALES: &[(&str, &str)] = &[
    ("en-US", "English (US)"),
    ("de-DE", "Deutsch"),
    ("fr-FR", "Français"),
    ("ar-EG", "العربية"),
    ("en-US-u-fw-mon", "English (US), weeks from Monday"),
    ("ja-JP", "日本語"),
    ("fa-IR", "فارسی"),
];

struct Dates {
    example: Example,
    fields: [String; 4],
    locale: &'static str,
    first: u32,
    fixed: bool,
}

pub(crate) fn open(example: Example, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    window.use_state(cx, |_, _| Dates {
        example,
        fields: match example {
            Example::Values => ["2026", "2", "30", DAY],
            Example::Days => ["2026-12-24", "3", "", ""],
            Example::Months => ["2026-01-31", "", "", ""],
            Example::Parse => ["10/16/26", DAY, "", ""],
            _ => [""; 4],
        }
        .map(String::from),
        first: 1,
        fixed: true,
        locale: "en-US",
    })
}

impl Dates {
    fn parsed_date(&self) -> Option<ISODate> {
        let reference = &self.fields[1];
        parse_date(
            &self.fields[0],
            Some(self.locale),
            ParseDateOptions {
                reference_date: Some(if is_iso_date(reference.as_str()) {
                    reference.clone()
                } else {
                    DAY.into()
                }),
            },
        )
    }

    fn result(&self) -> String {
        let [a, b, c, picked] = &self.fields;
        match self.example {
            Example::Values => {
                let built = iso_date(
                    a.parse().unwrap_or(0),
                    b.parse().unwrap_or(0),
                    c.parse().unwrap_or(0),
                );
                let parts = date_parts(picked.as_str()).map_or_else(
                    || "Pick a date".into(),
                    |p| format!("year {}, month {}, day {}", p.year, p.month, p.day),
                );
                format!("{} · {parts}", built.as_deref().unwrap_or("no such day"))
            }
            Example::Days => {
                let check_in = clamp_date(
                    if is_iso_date(a.as_str()) { a } else { DAY },
                    Some("2026-11-01"),
                    Some("2027-01-31"),
                );
                let check_out = add_days(&check_in, b.parse::<i64>().unwrap_or(1).clamp(1, 14));
                let weekdays = weekday_names(Some("en-US"), WeekdayWidth::Long, 0);
                format!(
                    "Check-out {check_out}\nCheck-in {} {check_in}, {} days after Oct 16",
                    weekdays[weekday(&check_in) as usize],
                    days_between(DAY, &check_in)
                )
            }
            Example::Parse => self.parsed_date().map_or_else(
                || "not a date".into(),
                |date| format!("{date}, {}", format_date(&date, Some(self.locale), None)),
            ),
            _ => String::new(),
        }
    }

    fn log_change(&self) {
        let result = self.result();
        if self.example == Example::Parse {
            log(format!("“{}”: {result}", self.fields[0]));
        } else {
            log(result);
        }
    }

    fn field(&self, label: &'static str, index: usize, cx: &mut Context<Self>) -> Field {
        let owner = cx.weak_entity();
        styles::field(Field::new())
            .child(styles::field_label(FieldLabel::new()).child(label))
            .child(
                Input::new()
                    .value(self.fields[index].clone())
                    .when(self.example == Example::Parse && index == 0, |input| {
                        input.placeholder(date_pattern(Some(self.locale)).placeholder)
                    })
                    .border_1()
                    .border_color(styles::colors().line)
                    .rounded_md()
                    .p_1()
                    .on_value_change(move |text, _, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.fields[index] = text.to_string();
                            this.log_change();
                            cx.notify();
                        });
                    }),
            )
    }

    fn locale_picker(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let choices: &[usize] = match self.example {
            Example::Grid => &[0, 1],
            Example::Parse => &[0, 1, 2, 3],
            _ => &[0, 4, 1, 2, 5, 6],
        };
        let owner = cx.weak_entity();
        let label = LOCALES.iter().find(|p| p.0 == self.locale).unwrap().1;
        Select::new()
            .value(Some(self.locale))
            .on_value_change(move |value, _, _, cx| {
                if let Some((locale, _)) = LOCALES.iter().find(|p| Some(p.0) == value.as_deref()) {
                    let _ = owner.update(cx, |this, cx| {
                        this.locale = locale;
                        if this.example == Example::Parse {
                            this.log_change();
                        }
                        cx.notify();
                    });
                }
            })
            .child(styles::trigger(SelectTrigger::new().aria_label("Locale")).child(label))
            .child(
                styles::content(SelectContent::new()).children(
                    choices
                        .iter()
                        .map(|&i| styles::item(SelectItem::new(LOCALES[i].0)).child(LOCALES[i].1)),
                ),
            )
    }

    fn months(&self, cx: &mut Context<Self>) -> Div {
        let current = &self.fields[0];
        let first = self.first;
        let parts = date_parts(current.as_str()).unwrap();
        styles::stack()
            .child(
                styles::row().flex_wrap().children(
                    [
                        ("− Month", add_months(current, -1)),
                        ("+ Month", add_months(current, 1)),
                        ("+ Year", add_years(current, 1)),
                        ("Reset", "2026-01-31".into()),
                    ]
                    .map(|(label, date)| {
                        styles::button(Button::new(), false)
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.fields[0] = date.clone();
                                cx.notify();
                            }))
                    }),
                ),
            )
            .child("Weeks start on")
            .child(styles::row().flex_wrap().children(
                [(0, "Sunday"), (1, "Monday"), (6, "Saturday")].map(|(day, name)| {
                    styles::button(Button::new(), day == first)
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.first = day;
                            cx.notify();
                        }))
                }),
            ))
            .child(current.clone())
            .child(format!(
                "Week {} – {}",
                start_of_week(current, first),
                end_of_week(current, first)
            ))
            .child(format!(
                "Month {} – {} ({} days)",
                start_of_month(current),
                end_of_month(current),
                days_in_month(parts.year, parts.month)
            ))
    }
}

impl Render for Dates {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let locale = Some(self.locale);
        let base = styles::stack();
        match self.example {
            Example::Values => base
                .child(
                    styles::row().children(
                        ["Year", "Month", "Day"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| div().flex_1().child(self.field(label, i, cx))),
                    ),
                )
                .child(self.field("Picked date", 3, cx))
                .child(
                    styles::button(Button::new(), false)
                        .child("Today")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.fields[3] = today_date(None);
                            log(this.result());
                            cx.notify();
                        })),
                )
                .child(self.result()),
            Example::Days => base
                .child(self.field("Check-in", 0, cx))
                .child(self.field("Nights", 1, cx))
                .child(self.result()),
            Example::Months => self.months(cx),
            Example::Grid => {
                base.child(self.locale_picker(cx))
                    .child(calendar::standard(CalendarOptions {
                        default_value: Some(CalendarValue::Single(Some(DAY.into()))),
                        locale: Some(self.locale.into()),
                        week_starts_on: Some(first_day_of_week(locale)),
                        ..Default::default()
                    }))
            }
            Example::Sizes => {
                let owner = cx.weak_entity();
                base.child(
                    styles::row()
                        .child(
                            Checkbox::new()
                                .aria_label("Six weeks each")
                                .checked(self.fixed)
                                .map(styles::checkbox)
                                .child(
                                    CheckboxIndicator::new()
                                        .map(styles::checkbox_indicator)
                                        .child(styles::check_icon()),
                                )
                                .on_checked_change(move |checked, _, _, cx| {
                                    let _ = owner.update(cx, |this, cx| {
                                        this.fixed = *checked == true.into();
                                        cx.notify();
                                    });
                                }),
                        )
                        .child("Six weeks each"),
                )
                .child(styles::row().flex_wrap().items_start().children(
                    ["2026-02-01", "2026-03-01", "2026-08-01"].map(|month| {
                        let weeks = month_grid(
                            month,
                            MonthGridOptions {
                                week_starts_on: Some(0),
                                fixed_weeks: Some(self.fixed),
                            },
                        );
                        div()
                            .flex()
                            .flex_col()
                            .gap_0()
                            .child(format!(
                                "{} · {}",
                                format_date(
                                    month,
                                    Some("en-US"),
                                    Some(DateTimeFormatOptions {
                                        month: Some(MonthFormat::Long),
                                        year: Some(NumericFormat::Numeric),
                                        ..Default::default()
                                    })
                                ),
                                weeks.len()
                            ))
                            .children(weeks.into_iter().map(|week| {
                                div().flex().gap_1().children(week.into_iter().map(|day| {
                                    div()
                                        .w(px(17.))
                                        .whitespace_nowrap()
                                        .text_size(px(11.))
                                        .line_height(px(15.))
                                        .text_center()
                                        .rounded_sm()
                                        .when(!is_same_month(&day, month), |d| {
                                            d.text_color(styles::colors().muted)
                                        })
                                        .child(day[8..].trim_start_matches('0').to_owned())
                                }))
                            }))
                    }),
                ))
            }
            Example::Locale => {
                let label = DateTimeFormatOptions {
                    month: Some(MonthFormat::Long),
                    day: Some(NumericFormat::Numeric),
                    ..Default::default()
                };
                let calendar = date_formatter(locale, &label).resolved_options().calendar;
                base.child(self.locale_picker(cx))
                    .child(
                        div().flex().text_xl().children(
                            format_date_to_parts(DAY, locale, Some(label))
                                .into_iter()
                                .map(|part| div().child(part.value)),
                        ),
                    )
                    .child(format!("Long  {}", format_date(DAY, locale, None)))
                    .child(format!(
                        "Range  {}",
                        format_date_range(DAY, "2026-10-20", locale, None)
                    ))
                    .child(format!(
                        "Week  {}",
                        weekday_names(locale, WeekdayWidth::Short, first_day_of_week(locale))
                            .join(" ")
                    ))
                    .child(format!(
                        "Months  {}, …",
                        month_names(locale, NameWidth::Short)[..4].join(", ")
                    ))
                    .child(format!("Calendar  {calendar}"))
            }
            Example::Today => base.children(
                [
                    ("Auckland", Some("Pacific/Auckland")),
                    ("Tokyo", Some("Asia/Tokyo")),
                    ("London", Some("Europe/London")),
                    ("Los Angeles", Some("America/Los_Angeles")),
                    ("Here", None),
                ]
                .map(|(city, zone)| {
                    styles::row()
                        .justify_between()
                        .child(city)
                        .child(format_date(
                            &today_date(zone),
                            Some("en-US"),
                            Some(DateTimeFormatOptions {
                                date_style: Some(DateStyle::Medium),
                                ..Default::default()
                            }),
                        ))
                }),
            ),
            Example::Parse => {
                let pattern = date_pattern(locale);
                let description = pattern
                    .fields
                    .iter()
                    .map(|field| match field {
                        DateField::Year => "year",
                        DateField::Month => "month",
                        DateField::Day => "day",
                    })
                    .collect::<Vec<_>>()
                    .join(&format!(" {} ", pattern.separator));
                let result = self.result();
                base.child(self.locale_picker(cx))
                    .child(self.field("Reference date", 1, cx))
                    .child(
                        self.field("Date", 0, cx)
                            .child(FieldDescription::new().child(description)),
                    )
                    .child(
                        div()
                            .id("date-parse-result")
                            .role(gpui::Role::Status)
                            .aria_label(result.clone())
                            .child(result),
                    )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::shared::LOGGED;
    use crate::tests::{mount, nodes, press};
    use gpui::TestAppContext;

    #[gpui::test]
    fn fixing_the_day_rebuilds_the_iso_date(cx: &mut TestAppContext) {
        let cx = mount("behaviors/date-values", cx);
        press("tab tab tab ctrl-a 2 8", cx);
        assert!(
            LOGGED
                .take()
                .iter()
                .any(|message| message.contains("2026-02-28"))
        );
    }

    #[gpui::test]
    fn month_grid_has_a_locale_and_moves_across_weeks(cx: &mut TestAppContext) {
        let cx = mount("core/month-grid", cx);
        assert_eq!(nodes("ComboBox", cx).len(), 1);
        press("tab tab tab tab down", cx);
        let focused = crate::tests::focused(cx);
        assert!(
            focused["label"].as_str().is_some_and(|s| s.contains("23")),
            "{focused}"
        );
    }

    #[gpui::test]
    fn changing_the_reference_date_changes_the_parsed_century(cx: &mut TestAppContext) {
        let cx = mount("behaviors/date-parse", cx);
        let parsed = |cx: &mut gpui::VisualTestContext| {
            nodes("Status", cx)
                .into_iter()
                .find_map(|node| node["label"].as_str().map(str::to_owned))
                .unwrap()
        };
        assert!(parsed(cx).starts_with("2026-10-16, "));
        press("tab tab ctrl-a 2 1 0 6 - 1 0 - 1 6", cx);
        assert!(parsed(cx).starts_with("2126-10-16, "));
    }
}
