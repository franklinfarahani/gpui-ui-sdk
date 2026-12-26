use crate::shared::styles;
use gpui::{App, Window, div, prelude::*};
use gpui_ui_sdk::tabs::{
    Tabs, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab, TabsTabProps,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let folders = [
        ("inbox", "Inbox", 12, "12 conversations, 3 of them unread."),
        (
            "unread",
            "Unread",
            3,
            "Hollis Grant, Inès Moreau and Kofi Mensah wrote to you.",
        ),
        (
            "archived",
            "Archived",
            0,
            "Nothing archived yet. Archived mail stays searchable.",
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
            .children(folders.map(|(value, label, count, _)| {
                TabsTab::with_props(TabsTabProps {
                    value: value.into(),
                    disabled: false,
                })
                .aria_label(label)
                .child(label)
                .children((count > 0).then(|| {
                    div()
                        .text_xs()
                        .rounded_full()
                        .bg(colors.surface_2)
                        .px_1()
                        .child(count.to_string())
                }))
                .render(move |props, state, _, _| {
                    props.apply(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_3()
                            .py_2()
                            .rounded_md()
                            .when(state.selected, |button| button.bg(colors.paper)),
                    )
                })
            })),
    )
    .children(folders.map(|(value, _, _, text)| {
        TabsPanel::with_props(TabsPanelProps {
            value: value.into(),
            keep_mounted: false,
            ..Default::default()
        })
        .text_color(colors.muted)
        .p_3()
        .child(text)
    }))
}
