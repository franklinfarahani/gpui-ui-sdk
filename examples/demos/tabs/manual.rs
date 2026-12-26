use crate::shared::styles;
use gpui::{App, Window, prelude::*};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Input,
    tabs::{
        Tabs, TabsActivation, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab,
        TabsTabProps,
    },
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Tabs::with_options(TabsOptions {
        default_value: Some(Some("preview".into())),
        activation: TabsActivation::Manual,
        ..Default::default()
    })
    .flex()
    .flex_col()
    .gap_3()
    .child(
        TabsList::with_props(())
            .aria_label("Snippet")
            .flex()
            .gap_1()
            .bg(colors.surface_2)
            .rounded_md()
            .p_1()
            .children(
                [("preview", "Preview"), ("code", "Code")].map(|(value, label)| {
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
    .child(
        TabsPanel::with_props(TabsPanelProps {
            value: "preview".into(),
            keep_mounted: false,
            ..Default::default()
        })
        .p_3()
        .child("Welcome back, Hollis. You have 3 unread messages."),
    )
    .child(
        TabsPanel::with_props(TabsPanelProps {
            value: "code".into(),
            keep_mounted: false,
            ..Default::default()
        })
        .p_3()
        .child(
            Field::new()
                .flex()
                .flex_col()
                .gap_2()
                .child(FieldLabel::new().child("Source"))
                .child(
                    Input::new()
                        .default_value(r#"<Welcome name="Hollis" unread={3} />"#)
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md()
                        .px_2()
                        .py_1(),
                ),
        ),
    )
}
