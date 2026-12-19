use crate::shared::styles::{self, check_icon, colors, hint};
use gpui::{App, Div, SharedString, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    select::*,
};

const MEMBERS: [(&str, &str, &str); 4] = [
    ("hollis", "Hollis Grant", "hollis@example.com"),
    ("ines", "Inès Moreau", "ines@example.com"),
    ("kofi", "Kofi Mensah", "kofi@example.com"),
    ("wren", "Wren Takahashi", "wren@example.com"),
];

fn badge(name: &str) -> Div {
    let initial: SharedString = name.chars().take(1).collect::<String>().into();
    let c = colors();
    div()
        .size(px(22.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(c.ink)
        .text_color(c.paper)
        .text_size(px(11.))
        .child(initial)
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    Field::new()
        .map(styles::field)
        .child(FieldLabel::new().map(styles::field_label).child("Reviewer"))
        .child(
            Select::new()
                .default_value("hollis")
                .child(
                    // The app's own element, as upstream's `render` gives it.
                    SelectTrigger::new()
                        .render(|props, _, _, _| {
                            let c = colors();
                            props
                                .apply(div())
                                .h(px(40.))
                                .min_w(px(192.))
                                .px(px(9.))
                                .flex()
                                .items_center()
                                .gap_2()
                                .rounded(px(8.))
                                .border_1()
                                .border_color(c.ink)
                                .bg(c.paper)
                        })
                        .child(SelectValue::new().with_state(|value, state| {
                            value
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(badge(&state.label))
                                .child(state.label.clone())
                        })),
                )
                .child(
                    SelectContent::new()
                        .map(styles::content)
                        .children(MEMBERS.map(|(value, name, email)| {
                            SelectItem::new(value)
                                .label(name)
                                .disabled(value == "wren")
                                .map(styles::item)
                                .with_state(move |item, state| {
                                    item.child(badge(name))
                                        .child(div().flex().flex_col().child(name).child(
                                            hint().child(if state.disabled {
                                                "Out of office"
                                            } else {
                                                email
                                            }),
                                        ))
                                        .child(SelectItemIndicator::new().render(
                                            |props, indicator, _, _| {
                                                props
                                                    .apply(div().absolute().right(px(9.)))
                                                    .when(indicator.selected, |icon| {
                                                        icon.child(check_icon())
                                                    })
                                            },
                                        ))
                                })
                        })),
                ),
        )
}
