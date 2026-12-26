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
                .rounded_sm()
                .bg(colors.surface_2),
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
                .focus_visible(move |style| style.bg(colors.surface_2))
                .with_state(|item, state| {
                    if state.disabled {
                        item.opacity(0.5)
                    } else {
                        item
                    }
                })
                .child(label)
        }))
}

fn options(value: &'static str) -> SegmentedControlOptions {
    let mut options = SegmentedControlOptions::default();
    options.default_value = Some(Some(value.into()));
    options
}
