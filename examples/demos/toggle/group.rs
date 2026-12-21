use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::toggle::{
    Toggle, ToggleGroup, ToggleGroupOptions, ToggleIcon, ToggleIconProps, ToggleOptions,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let options = ToggleGroupOptions {
        multiple: true,
        ..Default::default()
    };
    ToggleGroup::with_options(options)
        .aria_label("Text formatting")
        .flex()
        .gap_1()
        .children(
            [
                ("bold", "Bold", "B"),
                ("italic", "Italic", "𝘐"),
                ("underline", "Underline", "U̲"),
            ]
            .map(|(key, label, icon)| button(key, label, icon, false)),
        )
}

pub(super) fn button(
    key: &'static str,
    label: &'static str,
    icon: impl IntoElement,
    mirror: bool,
) -> Toggle {
    let colors = styles::colors();
    Toggle::with_options(ToggleOptions {
        value: Some(key.into()),
        ..Default::default()
    })
    .id(key)
    .aria_label(label)
    .rounded_md()
    .border_1()
    .border_color(colors.line)
    .size_9()
    .flex()
    .items_center()
    .justify_center()
    .with_state(move |button, state| {
        button.when(state.pressed, |button| button.bg(colors.surface_2))
    })
    .child(ToggleIcon::with_props(ToggleIconProps { mirror }).child(icon))
}
