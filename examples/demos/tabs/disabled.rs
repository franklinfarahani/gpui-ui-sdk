use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::tabs::{
    Tabs, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab, TabsTabProps,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let items = [
        (
            "overview",
            "Overview",
            "Revenue, visitors and sign-ups for the last 30 days.",
            false,
        ),
        (
            "analytics",
            "Analytics",
            "Where your visitors come from and the pages they read most.",
            false,
        ),
        (
            "reports",
            "Reports",
            "Monthly reports are available on the Pro plan.",
            true,
        ),
    ];
    Tabs::with_options(TabsOptions {
        default_value: Some(Some("overview".into())),

        ..Default::default()
    })
    .flex()
    .flex_col()
    .gap_3()
    .child(
        TabsList::with_props(())
            .aria_label("Dashboard")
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
