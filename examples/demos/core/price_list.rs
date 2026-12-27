// Adapted from UI SDK's localized price example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, Render, Window, div, prelude::*};
use gpui_ui_sdk::{
    number::{NumberFormat, NumberFormatOptions, NumberStyle, format_number},
    select::{Select, SelectContent, SelectItem, SelectTrigger, SelectValue},
    text::{page_locale, user_locale},
};
use icu_collator::Collator;
use icu_list::ListFormatter;
use icu_locale_core::Locale;

const LANGUAGES: [(&str, &str); 4] = [
    ("en-US", "English"),
    ("de-DE", "Deutsch"),
    ("sv-SE", "Svenska"),
    ("ar-EG", "العربية"),
];

struct Prices {
    locale: &'static str,
}

impl Render for Prices {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        let locale = page_locale(Some(self.locale)).unwrap_or_default();
        let amount = format_number(
            Some(1234.5),
            Some(&locale),
            Some(NumberFormat::Options(&NumberFormatOptions {
                style: NumberStyle::Currency("EUR".into()),
                ..Default::default()
            })),
        );
        let language: Locale = locale.parse().expect("valid page language");
        let collator = Collator::try_new(language.clone().into(), Default::default())
            .expect("compiled collation data");
        let formatter = ListFormatter::try_new_and(language.into(), Default::default())
            .expect("compiled list patterns");
        let mut names = ["Örjan", "Zoë", "Åsa", "Anna"];
        names.sort_by(|a, b| collator.compare(a, b));
        let names = formatter.format_to_string(names.into_iter());
        styles::stack()
            .child(
                Select::new()
                    .default_value("en-US")
                    .on_value_change(move |value, _, _, cx| {
                        let Some((tag, _)) = value.as_ref().and_then(|value| {
                            LANGUAGES.iter().find(|(tag, _)| *tag == value.as_ref())
                        }) else {
                            return;
                        };
                        let _ = view.update(cx, |this, cx| {
                            this.locale = tag;
                            cx.notify();
                        });
                    })
                    .child(
                        SelectTrigger::new()
                            .aria_label("Language")
                            .map(styles::trigger)
                            .child(SelectValue::new()),
                    )
                    .child(
                        SelectContent::new().map(styles::content).children(
                            LANGUAGES.map(|(tag, name)| {
                                SelectItem::new(tag).map(styles::item).child(name)
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .id("localized-price")
                    .role(gpui::Role::Status)
                    .aria_label(amount.clone())
                    .aria_description(names.clone())
                    .child(amount),
            )
            .child(names)
            .child(format!(
                "Page: {locale}, you: {}",
                user_locale().unwrap_or_default()
            ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Prices { locale: "en-US" })
}
