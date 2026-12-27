// Adapted from UI SDK's language-tag example (Apache-2.0).
use crate::shared::styles;
use gpui::{App, Context, Render, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    date::{DateStyle, DateTimeFormatOptions, format_date},
    field::{Field, FieldLabel},
    input::Input,
    text::to_locale,
};

struct Tag(SharedString);

impl Render for Tag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let locale = to_locale(&self.0);
        let label = locale.as_ref().map_or_else(
            || "Not a language tag".into(),
            |locale| format!("Resolved language tag {locale}"),
        );
        let date = format_date(
            "2026-10-21",
            locale.as_deref(),
            Some(DateTimeFormatOptions {
                date_style: Some(DateStyle::Long),
                ..Default::default()
            }),
        );
        let view = cx.weak_entity();
        let colors = styles::colors();
        styles::stack()
            .child(
                Field::new()
                    .child(FieldLabel::new().child("Language tag"))
                    .child(
                        Input::new()
                            .default_value("en_US")
                            .border_1()
                            .border_color(colors.line)
                            .p_1()
                            .on_value_change(move |tag, _, _, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    this.0 = tag.clone();
                                    cx.notify();
                                });
                            }),
                    ),
            )
            .child(
                div()
                    .id("locale-tag")
                    .role(gpui::Role::Status)
                    .aria_label(label.clone())
                    .aria_description(date.clone())
                    .child(label),
            )
            .child(date)
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Tag("en_US".into()))
}
