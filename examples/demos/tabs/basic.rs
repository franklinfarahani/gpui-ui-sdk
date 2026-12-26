use crate::shared::styles;
use gpui::{App, Window, prelude::*, px};
use gpui_ui_sdk::tabs::{
    Tabs, TabsList, TabsOptions, TabsPanel, TabsPanelProps, TabsTab, TabsTabProps,
};

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    Tabs::with_options(TabsOptions {
        default_value: Some(Some("account".into())),
        ..Default::default()
    })
    .w_full()
    .flex()
    .flex_col()
    .gap_3()
    .child(
        TabsList::with_props(())
            .aria_label("Settings")
            .flex()
            .gap_1()
            .bg(colors.surface_2)
            .rounded_md()
            .p_1()
            .children([("account", "Account"), ("password", "Password")].map(
                |(value, text)| {
                    TabsTab::with_props(TabsTabProps { value: value.into(), disabled: false })
                        .child(text)
                        .render(move |props, state, _, _| {
                            props.apply(gpui::div().rounded_md().px_3().py_1()
                                .when(state.selected, |tab| tab.bg(colors.paper)))
                        })
                },
            )),
    )
    .children([
        ("account", "Update your name, email address and profile photo. Your team sees changes right away."),
        ("password", "Choose a new password for hollis@example.com. You stay signed in on this device."),
    ].map(|(value, text)| {
        TabsPanel::with_props(TabsPanelProps { value: value.into(), keep_mounted: false, ..Default::default() })
            .p_3().max_w(px(320.)).text_color(colors.muted).child(text)
    }))
}
