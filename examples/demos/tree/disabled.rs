use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::{
    lists::TreeItemData,
    switch::{Switch, SwitchThumb},
    tree::{Tree, TreeOptions},
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let setting = window.use_state(cx, |_, _| true);
    let focusable = *setting.read(cx);
    let colors = styles::colors();
    let row = |value: &'static str, label: &'static str, disabled| TreeItemData {
        value: value.into(),
        label: label.into(),
        disabled,
        ..Default::default()
    };
    let items = vec![
        TreeItemData {
            children: Some(vec![
                row("free", "Free", false),
                row("pro", "Pro", false),
                row("enterprise", "Enterprise", true),
            ]),
            ..row("plans", "Plans", false)
        },
        TreeItemData {
            children: Some(vec![row("starter", "Starter", false)]),
            ..row("legacy", "Legacy plans", true)
        },
        row("custom", "Custom", false),
    ];
    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .child(
            div()
                .flex()
                .gap_2()
                .items_center()
                .child(
                    Switch::new()
                        .aria_label("Focusable when disabled")
                        .checked(focusable)
                        .on_checked_change(move |value, _, _, cx| {
                            setting.update(cx, |current, cx| {
                                *current = *value;
                                cx.notify();
                            })
                        })
                        .w(px(32.))
                        .p(px(2.))
                        .flex()
                        .rounded_full()
                        .bg(colors.surface_2)
                        .when(focusable, |s| s.justify_end())
                        .child(
                            SwitchThumb::new()
                                .size(px(14.))
                                .rounded_full()
                                .bg(colors.ink),
                        ),
                )
                .child("Focusable when disabled"),
        )
        .child(
            Tree::with_options(TreeOptions {
                items: items.clone(),
                default_expanded: vec!["plans".into()],
                focusable_when_disabled: focusable,
                ..Default::default()
            })
            .aria_label("Plans")
            .children(items.iter().map(super::demo::item)),
        )
}
