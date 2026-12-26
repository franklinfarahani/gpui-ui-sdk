use crate::shared::{log, styles};
use gpui::{App, SharedString, Window, div, prelude::*};
use gpui_ui_sdk::{
    button::Button,
    tabs::{
        Tabs, TabsChangeOptions, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab,
        TabsTabProps, create_tabs_controller,
    },
};
use std::rc::Rc;

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let controller = window
        .use_state(cx, |_, _| create_tabs_controller())
        .read(cx)
        .clone();
    let selected = window.use_state(cx, |_, _| Some(SharedString::from("inbox")));
    let current = selected.read(cx).clone();
    let select_sent = controller.clone();
    let colors = styles::colors();
    let items = [
        (
            "inbox",
            "Inbox",
            "3 unread messages from Hollis Grant and Inès Moreau.",
        ),
        (
            "drafts",
            "Drafts",
            "2 drafts, the last one edited yesterday at 4:12 PM.",
        ),
        ("sent", "Sent", "12 messages sent this week, all delivered."),
    ];
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            Button::new()
                .map(|button| styles::button(button, false))
                .child("Show Sent Mail")
                .on_click(move |_, window, cx| {
                    select_sent.select("sent".into(), TabsChangeOptions::default(), window, cx);
                }),
        )
        .child(
            Tabs::with_options(TabsOptions {
                value: Some(current),
                controller: Some(controller),
                on_value_change: Some(Rc::new(move |value, details, _, cx| {
                    log(format!(
                        "value: {} ({:?})",
                        value.as_deref().unwrap_or("None"),
                        details.reason
                    ));
                    selected.update(cx, |selected, cx| {
                        selected.clone_from(value);
                        cx.notify();
                    });
                })),
                ..Default::default()
            })
            .flex()
            .flex_col()
            .gap_3()
            .child(
                TabsList::with_props(())
                    .aria_label("Mail")
                    .flex()
                    .gap_1()
                    .rounded_md()
                    .bg(colors.surface_2)
                    .p_1()
                    .children(items.map(|(value, label, _)| {
                        TabsTab::with_props(TabsTabProps {
                            value: value.into(),
                            disabled: false,
                        })
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .with_state(move |tab, state| {
                            tab.when(state.selected, |tab| tab.bg(colors.paper))
                        })
                        .child(label)
                    })),
            )
            .children(items.map(|(value, _, content)| {
                TabsPanel::with_props(TabsPanelProps {
                    value: value.into(),
                    keep_mounted: false,
                    ..Default::default()
                })
                .p_3()
                .text_color(colors.muted)
                .child(content)
            })),
        )
}
