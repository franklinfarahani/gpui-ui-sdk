// Adapted from UI SDK's inline-edit-profile example (Apache-2.0).
use crate::shared::styles;
use gpui::{
    AnyElement, App, BoxShadow, FontWeight, IntoElement, Role, Window, div, hsla, prelude::*, px,
};
use gpui_ui_sdk::button::Button;

pub(super) const PROFILE: [(&str, &str); 4] = [
    ("Name", "Maya"),
    ("Role", "Product designer"),
    ("Location", "Lisbon"),
    (
        "About",
        "I design the tools our support team uses every day. Ask me about color, maps or sourdough.",
    ),
];

fn definition(label: &'static str, value: impl IntoElement) -> impl IntoElement {
    let colors = styles::colors();
    styles::row()
        .id(label)
        .items_start()
        .child(
            div()
                .id("term")
                .role(Role::Term)
                .aria_label(label)
                .w(px(52.))
                .flex_none()
                .pt_1()
                .text_size(px(13.))
                .text_color(colors.muted)
                .child(label),
        )
        .child(
            div()
                .id("definition")
                .role(Role::Definition)
                .min_w_0()
                .flex_1()
                .child(value),
        )
}

pub(super) fn card([name, role, location, about]: [AnyElement; 4]) -> impl IntoElement {
    let colors = styles::colors();
    styles::stack()
        .id("member-card")
        .debug_selector(|| "profile-card".to_owned())
        .role(Role::Group)
        .aria_label("Profile")
        .max_w(px(416.))
        .gap_4()
        .p_4()
        .rounded_lg()
        .bg(colors.surface_1)
        .shadow(vec![
            BoxShadow::new(px(0.), px(0.), colors.line.into()).spread_radius(px(1.)),
            BoxShadow::new(px(0.), px(1.), hsla(0., 0., 0.09, 0.05)).blur_radius(px(1.)),
        ])
        .child(
            styles::row()
                .gap_3()
                .child(
                    div()
                        .size(px(48.))
                        .flex_none()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(colors.tint)
                        .text_size(px(16.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("M"),
                )
                .child(
                    styles::stack()
                        .flex_1()
                        .min_w_0()
                        .gap_0()
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(div().text_color(colors.muted).child(role)),
                ),
        )
        .child(
            styles::stack()
                .id("profile-details")
                .role(Role::DescriptionList)
                .gap_2()
                .pt_4()
                .border_t_1()
                .border_color(colors.line_faint)
                .child(definition("Location", location))
                .child(definition("Email", div().py_1().child("maya@example.com")))
                .child(definition("About", about)),
        )
}

pub(super) fn pencil() -> Button {
    let colors = styles::colors();
    Button::new()
        .size(px(28.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .text_color(colors.muted)
        .hover(move |button| button.bg(colors.tint).text_color(colors.ink))
        .focus_visible(move |style| {
            styles::search_focus(style.bg(colors.surface_1).text_color(colors.ink))
        })
        .child(styles::Icon(
            "M21 7 9 19l-5 1 1-5L17 3a2 2 0 0 1 3 0l1 1a2 2 0 0 1 0 3ZM15 5l4 4",
            14.,
        ))
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    super::inline_edit_examples::example(window, cx, true)
}
