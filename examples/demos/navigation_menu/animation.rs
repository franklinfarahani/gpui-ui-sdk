use crate::shared::styles;
use gpui::{Animation, AnimationExt};
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::navigation_menu::*;
use std::{rc::Rc, time::Duration};

const GUIDES: [(&str, &str); 3] = [
    (
        "Introduction",
        "Unstyled components with one core for every framework.",
    ),
    (
        "Installation",
        "Add the package for your framework and render your first part.",
    ),
    (
        "Styling",
        "Style parts with data attributes, CSS variables and any CSS.",
    ),
];

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let sections = [
        ("guides", "Guides", &GUIDES[..]),
        ("components", "Components", &super::basic::COMPONENTS[..]),
    ];
    NavigationMenu::with_options(NavigationMenuOptions {
        on_value_change: Some(Rc::new(|value, _, _, _| {
            crate::shared::log(
                value
                    .as_ref()
                    .map_or_else(|| "Closing".to_owned(), |key| format!("Showing {key}")),
            )
        })),
        on_open_change_complete: Some(Rc::new(|open, _, _| {
            crate::shared::log(if open {
                "Finished opening"
            } else {
                "Finished closing"
            })
        })),
        ..Default::default()
    })
    .aria_label("Main")
    .child(
        NavigationMenuList::with_props(())
            .flex()
            .gap_2()
            .children(sections.map(|(value, label, links)| {
                NavigationMenuItem::with_props(NavigationMenuItemProps {
                    value: Some(value.into()),
                })
                .child(
                    NavigationMenuTrigger::with_props(Default::default()).render(
                        move |props, state, _, _| {
                            props.apply(
                                div()
                                    .flex()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .when(state.open, |button| button.bg(colors.surface_2))
                                    .child(label)
                                    .child("⌄"),
                            )
                        },
                    ),
                )
                .child(
                    NavigationMenuContent::with_props(Default::default())
                        .aria_label(label)
                        .render(move |props, state, _, _| {
                            let panel = div()
                                .w(px(300.))
                                .p_2()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.line)
                                .bg(colors.paper)
                                .flex()
                                .flex_col()
                                .gap_1();
                            let panel = props.apply(panel);
                            match state.motion {
                                Some(
                                    NavigationMenuMotion::FromStart | NavigationMenuMotion::FromEnd,
                                ) => {
                                    let direction =
                                        if state.motion == Some(NavigationMenuMotion::FromStart) {
                                            -1.
                                        } else {
                                            1.
                                        };
                                    panel
                                        .with_animation(
                                            (value, if direction < 0. { 0_usize } else { 1_usize }),
                                            Animation::new(Duration::from_millis(150)),
                                            move |panel, progress| {
                                                panel
                                                    .relative()
                                                    .left(px(direction * (1. - progress) * 12.))
                                            },
                                        )
                                        .into_any_element()
                                }
                                _ => panel.into_any_element(),
                            }
                        })
                        .children(
                            links.iter().map(|&(label, description)| {
                                super::basic::link(label, description)
                            }),
                        ),
                )
            })),
    )
    .child(NavigationMenuViewport::with_props(
        NavigationMenuViewportProps {
            side_offset: Some(px(8.)),
            ..Default::default()
        },
    ))
}
