use crate::shared::styles;
use gpui::{div, prelude::*};
use gpui_ui_sdk::collapsible::{Collapsible, CollapsiblePanel, CollapsibleTrigger};

demos!(
    animation,
    basic,
    controlled,
    find_in_page,
    keep_mounted,
    render,
    rtl
);

fn disclosure(root: Collapsible, keep: bool, search: bool) -> Collapsible {
    card(
        root,
        "Project details",
        None,
        CollapsiblePanel::new()
            .keep_mounted(keep)
            .hidden_until_found(search)
            .child(
                div()
                    .p_2()
                    .child("Owner: Sarah Chen")
                    .child(div().child("Status: In progress")),
            ),
    )
}

fn card(
    root: Collapsible,
    title: &'static str,
    summary: Option<&'static str>,
    panel: CollapsiblePanel,
) -> Collapsible {
    let colors = styles::colors();
    root.w_full()
        .max_w(gpui::px(360.))
        .child(
            CollapsibleTrigger::new()
                .w_full()
                .flex()
                .justify_between()
                .p_2()
                .border_1()
                .border_color(colors.line)
                .rounded_md()
                .bg(colors.paper)
                .focus_visible(styles::search_focus)
                .aria_label(title)
                .with_state(move |trigger, state| {
                    trigger
                        .child(div().flex().flex_col().child(title).children(summary))
                        .child(if state.open { "−" } else { "+" })
                }),
        )
        .child(panel)
}
