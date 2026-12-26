use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::button::Button;
use gpui_ui_sdk::tabs::{
    Tabs, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab, TabsTabIcon, TabsTabIconProps,
    TabsTabProps,
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let direction = window.use_keyed_state("tabs-icon-direction", cx, |_, _| false);
    let rtl = *direction.read(cx);
    let colors = styles::colors();
    let items = [
        (
            "inbox",
            "Inbox",
            "3 new messages from Inès Moreau and Kofi Mensah.",
            false,
            "✉",
        ),
        (
            "replies",
            "Replies",
            "Wren Takahashi replied to your message about the launch.",
            false,
            "↩",
        ),
        (
            "archive",
            "Archive",
            "Messages you archived stay here and in search.",
            false,
            "▣",
        ),
    ];
    let tabs = Tabs::with_options(TabsOptions {
        rtl,
        default_value: Some(Some("inbox".into())),

        ..Default::default()
    })
    .flex()
    .flex_col()
    .gap_3()
    .child(
        TabsList::with_props(())
            .aria_label("Mail")
            .flex()
            .when(rtl, |list| list.flex_row_reverse())
            .gap_1()
            .rounded_md()
            .bg(colors.surface_2)
            .p_1()
            .children(items.map(|(value, label, _, disabled, icon)| {
                TabsTab::with_props(TabsTabProps {
                    value: value.into(),
                    disabled,
                })
                .flex()
                .items_center()
                .when(rtl, |tab| tab.flex_row_reverse())
                .gap_2()
                .child(
                    TabsTabIcon::with_props(TabsTabIconProps {
                        mirror: value == "replies",
                    })
                    .render(move |props, state, _, _| {
                        let symbol = if rtl && state.mirror { "↪" } else { icon };
                        props.apply(div().child(symbol))
                    }),
                )
                .child(label)
                .with_state(move |tab, state| {
                    tab.when(state.selected, |tab| tab.bg(colors.paper))
                        .when(state.disabled, |tab| tab.text_color(colors.muted))
                })
                .rounded_md()
                .px_3()
                .py_1()
            })),
    )
    .children(items.map(|(value, _, content, ..)| {
        TabsPanel::with_props(TabsPanelProps {
            value: value.into(),
            keep_mounted: false,
            ..Default::default()
        })
        .p_3()
        .text_color(colors.muted)
        .child(content)
    }));
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            styles::button(Button::new(), false)
                .child(if rtl {
                    "Left to right"
                } else {
                    "Right to left"
                })
                .on_click(move |_, _, cx| {
                    direction.update(cx, |rtl, cx| {
                        *rtl = !*rtl;
                        cx.notify();
                    })
                }),
        )
        .child(tabs)
}
