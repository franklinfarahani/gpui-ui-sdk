use crate::shared::styles;
use gpui::{prelude::*, px};
use gpui_ui_sdk::segmented_control::{
    SegmentedControl, SegmentedControlIndicator, SegmentedControlItem, SegmentedControlOptions,
    SegmentedControlOrientation,
};

demos!(basic, controlled, disabled, form, vertical);

fn choices(
    options: SegmentedControlOptions,
    label: &'static str,
    choices: &[(&'static str, &'static str)],
    disabled: Option<&'static str>,
) -> SegmentedControl {
    let colors = styles::colors();
    let vertical = options.orientation == SegmentedControlOrientation::Vertical;
    SegmentedControl::with_options(options)
        .aria_label(label)
        .relative()
        .flex()
        .when(vertical, |group| group.flex_col())
        .w_full()
        .max_w(px(310.))
        .gap_1()
        .p_1()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .child(
            SegmentedControlIndicator::new()
                .absolute()
                .rounded_sm()
                .border_1()
                .border_color(colors.ink)
                .bg(colors.surface_1)
                .with_state(|indicator, state| match state.bounds {
                    Some(bounds) => indicator
                        .left(bounds.origin.x)
                        .top(bounds.origin.y)
                        .w(bounds.size.width)
                        .h(bounds.size.height),
                    None => indicator.hidden(),
                }),
        )
        .children(choices.iter().copied().map(|(key, label)| {
            SegmentedControlItem::new(key)
                .disabled(disabled == Some(key))
                .flex_1()
                .p_2()
                .justify_center()
                .items_center()
                .flex()
                .rounded_sm()
                .border_1()
                .border_color(gpui::transparent_black())
                .focus_visible(move |style| styles::search_focus(style).bg(colors.tint))
                .with_state(move |item, state| {
                    item.text_color(if state.checked {
                        colors.ink
                    } else {
                        colors.muted
                    })
                    .when(state.disabled, |item| item.opacity(0.5))
                })
                .child(label)
        }))
}

fn options(value: &'static str) -> SegmentedControlOptions {
    let mut options = SegmentedControlOptions::default();
    options.default_value = Some(Some(value.into()));
    options
}
