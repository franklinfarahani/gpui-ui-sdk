use crate::shared::{log, styles};
use gpui::{prelude::*, px};
use gpui_ui_sdk::toggle::Toggle;
use gpui_ui_sdk::toolbar::{Toolbar, ToolbarButton};

demos!(
    controller,
    demo,
    disabled,
    group,
    input,
    link,
    r#loop,
    menu,
    rtl,
    select,
    toggle_group,
    vertical
);

fn layout(root: Toolbar) -> Toolbar {
    let colors = styles::colors();
    root.aria_label("Edit")
        .flex()
        .flex_wrap()
        .gap_1()
        .p_1()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
}

fn command(key: &'static str, label: &'static str) -> ToolbarButton {
    let colors = styles::colors();
    ToolbarButton::new()
        .key(key)
        .px_2()
        .h(px(32.))
        .flex()
        .items_center()
        .rounded_sm()
        .hover(move |style| style.bg(colors.tint))
        .bg(styles::colors().paper)
        .focus_visible(styles::search_focus)
        .with_state(|part, state| {
            if state.disabled {
                part.opacity(0.5)
            } else {
                part
            }
        })
        .child(label)
        .on_press(move |_, _, _| log(label))
}

fn separator() -> gpui_ui_sdk::toolbar::ToolbarSeparator {
    gpui_ui_sdk::toolbar::ToolbarSeparator::new()
        .w_px()
        .h_5()
        .bg(styles::colors().line)
}

fn style_toggle(toggle: Toggle) -> Toggle {
    let colors = styles::colors();
    toggle
        .px_2()
        .h(px(32.))
        .flex()
        .items_center()
        .rounded_sm()
        .border_1()
        .border_color(gpui::transparent_black())
        .hover(move |style| style.bg(colors.tint))
        .bg(styles::colors().paper)
        .focus_visible(styles::search_focus)
        .with_state(move |toggle, state| {
            toggle
                .when(state.pressed, |toggle| {
                    toggle.bg(colors.tint).border_color(colors.ink)
                })
                .when(state.disabled, |toggle| toggle.opacity(0.5))
        })
}

fn tools(
    label: &'static str,
    vertical: bool,
    options: gpui_ui_sdk::toggle::ToggleGroupOptions,
    items: &[(&'static str, &'static str)],
) -> gpui_ui_sdk::toggle::ToggleGroup {
    use gpui_ui_sdk::toggle::{ToggleGroup, ToggleOptions};
    ToggleGroup::with_options(options)
        .aria_label(label)
        .flex()
        .when_else(
            vertical,
            |group| group.flex_col(),
            |group| group.flex_wrap(),
        )
        .children(items.iter().map(|&(key, label)| {
            style_toggle(Toggle::with_options(ToggleOptions {
                value: Some(key.into()),
                ..Default::default()
            }))
            .id(key)
            .aria_label(label)
            .child(label)
        }))
}
