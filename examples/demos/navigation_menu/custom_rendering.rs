use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::navigation_menu::*;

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
        ("components", "Components", &super::basic::COMPONENTS[..4]),
    ];
    NavigationMenu::with_options(Default::default())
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
                                        .child(if state.open { "−" } else { "+" }),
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
                                let motion = match state.motion {
                                    Some(NavigationMenuMotion::FromStart) => "Moved in from-start",
                                    Some(NavigationMenuMotion::FromEnd) => "Moved in from-end",
                                    Some(NavigationMenuMotion::ToStart) => "Moving out to-start",
                                    Some(NavigationMenuMotion::ToEnd) => "Moving out to-end",
                                    None => "Opened",
                                };
                                props.apply(
                                    panel.child(
                                        div()
                                            .px_2()
                                            .text_sm()
                                            .text_color(colors.muted)
                                            .child(motion),
                                    ),
                                )
                            })
                            .children(links.iter().enumerate().map(|(index, &(label, _))| {
                                NavigationMenuLink::with_props(NavigationMenuLinkProps {
                                    current: index == 0,
                                    ..Default::default()
                                })
                                .aria_label(label)
                                .render(
                                    move |props, state, _, _| {
                                        props.apply(
                                            div()
                                                .flex()
                                                .items_center()
                                                .justify_between()
                                                .px_2()
                                                .py_1()
                                                .rounded_md()
                                                .child(label)
                                                .when(state.current, |link| {
                                                    link.child(
                                                        div()
                                                            .text_sm()
                                                            .text_color(colors.muted)
                                                            .child("You’re here"),
                                                    )
                                                }),
                                        )
                                    },
                                )
                            })),
                    )
                }))
                .child(
                    NavigationMenuItem::with_props(NavigationMenuItemProps {
                        value: Some("pricing".into()),
                    })
                    .child(
                        NavigationMenuTrigger::with_props(NavigationMenuTriggerProps {
                            disabled: true,
                            ..Default::default()
                        })
                        .render(move |props, state, _, _| {
                            props.apply(div().flex().gap_2().px_2().py_1().child("Pricing").when(
                                state.disabled,
                                |button| {
                                    button.child(
                                        div().text_sm().text_color(colors.muted).child("Soon"),
                                    )
                                },
                            ))
                        }),
                    )
                    .child(
                        NavigationMenuContent::with_props(Default::default())
                            .child("Plans for teams."),
                    ),
                ),
        )
        .child(NavigationMenuViewport::with_props(
            NavigationMenuViewportProps {
                side_offset: Some(px(8.)),
                ..Default::default()
            },
        ))
}
