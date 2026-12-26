use crate::shared::styles;
use gpui::{App, Window, prelude::*, px};
use gpui_ui_sdk::{
    field::{Field, FieldLabel},
    input::Textarea,
    tabs::{Tabs, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab, TabsTabProps},
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Tabs::with_options(TabsOptions {
        default_value: Some(Some("reply".into())),
        ..Default::default()
    })
    .flex()
    .flex_col()
    .gap_3()
    .child(
        TabsList::with_props(())
            .aria_label("Comment")
            .flex()
            .gap_1()
            .bg(colors.surface_2)
            .rounded_md()
            .p_1()
            .children(
                [("reply", "Reply"), ("formatting", "Formatting")].map(|(value, label)| {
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
                }),
            ),
    )
    .child(
        TabsPanel::with_props(TabsPanelProps {
            value: "reply".into(),
            keep_mounted: true,
            ..Default::default()
        })
        .p_3()
        .child(
            Field::new()
                .flex()
                .flex_col()
                .gap_2()
                .child(FieldLabel::new().child("Message"))
                .child(
                    Textarea::new()
                        .placeholder("Write a reply…")
                        .h(px(75.))
                        .p_2()
                        .border_1()
                        .border_color(colors.line)
                        .rounded_md(),
                ),
        ),
    )
    .child(
        TabsPanel::with_props(TabsPanelProps {
            value: "formatting".into(),
            keep_mounted: false,
            ..Default::default()
        })
        .p_3()
        .flex()
        .flex_col()
        .gap_2()
        .child("Use **bold**, _italics_ and `code` to format your reply.")
        .child("Paste a link on its own line to show a preview."),
    )
}
