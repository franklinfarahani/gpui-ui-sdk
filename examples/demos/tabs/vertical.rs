use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::tabs::{
    Tabs, TabsList, TabsOptions, TabsOrientation, TabsPanel, TabsPanelProps, TabsTab, TabsTabProps,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Tabs::with_options(TabsOptions {
        default_value: Some(Some("general".into())),
        orientation: TabsOrientation::Vertical,
        ..Default::default()
    })
    .flex()
    .gap_3()
    .child(
        TabsList::with_props(())
            .aria_label("Preferences")
            .flex()
            .flex_col()
            .gap_1()
            .bg(colors.surface_2)
            .rounded_md()
            .p_1()
            .children(
                [
                    ("general", "General"),
                    ("security", "Security"),
                    ("integrations", "Integrations"),
                ]
                .map(|(value, label)| {
                    TabsTab::with_props(TabsTabProps {
                        value: value.into(),
                        disabled: false,
                    })
                    .rounded_md()
                    .px_3()
                    .py_1()
                    .with_state(move |tab, state| {
                        tab.when(state.selected, |tab| tab.bg(colors.paper))
                    })
                    .child(label)
                }),
            ),
    )
    .children(
        [
            (
                "general",
                "Choose your language, time zone and the page you start on.",
            ),
            (
                "security",
                "Manage passkeys, signed-in sessions and recovery codes.",
            ),
            (
                "integrations",
                "Connect your calendar and chat apps to get reminders.",
            ),
        ]
        .map(|(value, label)| {
            TabsPanel::with_props(TabsPanelProps {
                value: value.into(),
                keep_mounted: false,
                ..Default::default()
            })
            .flex_1()
            .p_3()
            .child(label)
        }),
    )
}
