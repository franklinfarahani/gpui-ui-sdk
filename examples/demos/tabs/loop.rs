use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::tabs::{
    Tabs, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab, TabsTabProps,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let items = [
        (
            "day",
            "Day",
            "128 visitors today, up 12% from yesterday.",
            false,
        ),
        (
            "week",
            "Week",
            "1,024 visitors this week, up 8% from last week.",
            false,
        ),
        (
            "month",
            "Month",
            "4,210 visitors this month, down 3% from last month.",
            false,
        ),
        (
            "year",
            "Year",
            "48,930 visitors this year, up 21% from last year.",
            false,
        ),
    ];
    Tabs::with_options(TabsOptions {
        default_value: Some(Some("day".into())),
        r#loop: false,
        ..Default::default()
    })
    .flex()
    .flex_col()
    .gap_3()
    .child(
        TabsList::with_props(())
            .aria_label("Range")
            .flex()
            .gap_1()
            .rounded_md()
            .bg(colors.surface_2)
            .p_1()
            .children(items.map(|(value, label, _, disabled)| {
                TabsTab::with_props(TabsTabProps {
                    value: value.into(),
                    disabled,
                })
                .flex()
                .items_center()
                .gap_2()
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
    }))
}
