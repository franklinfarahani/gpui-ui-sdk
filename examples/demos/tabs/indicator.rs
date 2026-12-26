use crate::shared::styles;
use gpui::{App, Bounds, Window, canvas, div, fill, point, prelude::*, px, size};
use gpui_ui_sdk::{
    button::Button,
    tabs::{
        Tabs, TabsIndicator, TabsList, TabsOptions, TabsOrientation, TabsPanel, TabsPanelProps,
        TabsTab, TabsTabProps,
    },
};

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    let orientation = window.use_state(cx, |_, _| TabsOrientation::Horizontal);
    let current = *orientation.read(cx);
    let vertical = current == TabsOrientation::Vertical;
    let colors = styles::colors();
    let items = [
        (
            "music",
            "Music",
            "312 songs in 24 albums, synced to this device.",
        ),
        (
            "podcasts",
            "Podcasts",
            "8 shows you follow, with 3 new episodes.",
        ),
        (
            "audiobooks",
            "Audiobooks",
            "2 books in progress, 6 hours left in total.",
        ),
    ];
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div().flex().gap_2().children(
                [
                    (TabsOrientation::Horizontal, "Horizontal"),
                    (TabsOrientation::Vertical, "Vertical"),
                ]
                .map(|(value, label)| {
                    let orientation = orientation.clone();
                    styles::button(Button::new(), current == value)
                        .child(label)
                        .on_click(move |_, _, cx| {
                            orientation.update(cx, |current, cx| {
                                *current = value;
                                cx.notify();
                            });
                        })
                }),
            ),
        )
        .child(
            Tabs::with_options(TabsOptions {
                default_value: Some(Some("music".into())),
                orientation: current,
                ..Default::default()
            })
            .flex()
            .when(!vertical, |root| root.flex_col())
            .gap_3()
            .child(
                TabsList::with_props(())
                    .aria_label("Library")
                    .relative()
                    .flex()
                    .gap_1()
                    .when(vertical, |list| list.flex_col())
                    .children(items.map(|(value, label, _)| {
                        TabsTab::with_props(TabsTabProps {
                            value: value.into(),
                            disabled: false,
                        })
                        .px_3()
                        .py_2()
                        .child(label)
                    }))
                    .child(
                        TabsIndicator::with_props(Default::default())
                            .absolute()
                            .size_full()
                            .with_state(move |indicator, state| {
                                let selected = state.bounds;
                                indicator.child(
                                    canvas(
                                        |_, _, _| (),
                                        move |_, (), window, _| {
                                            if let Some(bounds) = selected {
                                                let line = if vertical {
                                                    Bounds::new(
                                                        point(
                                                            bounds.right() - px(2.),
                                                            bounds.top(),
                                                        ),
                                                        size(px(2.), bounds.size.height),
                                                    )
                                                } else {
                                                    Bounds::new(
                                                        point(
                                                            bounds.left(),
                                                            bounds.bottom() - px(2.),
                                                        ),
                                                        size(bounds.size.width, px(2.)),
                                                    )
                                                };
                                                window.paint_quad(fill(line, colors.ink));
                                            }
                                        },
                                    )
                                    .size_full(),
                                )
                            }),
                    ),
            )
            .children(items.map(|(value, _, text)| {
                TabsPanel::with_props(TabsPanelProps {
                    value: value.into(),
                    keep_mounted: false,
                    ..Default::default()
                })
                .p_3()
                .text_color(colors.muted)
                .child(text)
            })),
        )
}
