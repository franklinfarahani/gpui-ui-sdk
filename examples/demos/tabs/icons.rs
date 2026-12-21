use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::tabs::{
    Tabs, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab, TabsTabIcon, TabsTabIconProps,
    TabsTabProps,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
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
    Tabs::with_options(TabsOptions {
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
                .gap_2()
                .child(
                    TabsTabIcon::with_props(TabsTabIconProps {
                        mirror: value == "replies",
                    })
                    .child(icon),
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
        })
        .p_3()
        .text_color(colors.muted)
        .child(content)
    }))
}
