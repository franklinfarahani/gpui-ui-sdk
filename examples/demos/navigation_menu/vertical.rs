use super::basic::{COMPONENTS, link, panel};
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

pub(super) fn section(
    value: &'static str,
    label: &'static str,
    vertical: bool,
) -> NavigationMenuItem {
    let colors = styles::colors();
    let arrow = if vertical { "›" } else { "⌄" };
    NavigationMenuItem::with_props(NavigationMenuItemProps {
        value: Some(value.into()),
    })
    .child(
        NavigationMenuTrigger::with_props(NavigationMenuTriggerProps::default())
            .child(label)
            .child(arrow)
            .render(move |props, state, _, _| {
                props.apply(
                    div()
                        .flex()
                        .justify_between()
                        .gap_3()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .when(state.open, |trigger| trigger.bg(colors.surface_2)),
                )
            }),
    )
}

pub(super) fn menu(options: NavigationMenuOptions, label: &'static str) -> NavigationMenu {
    let vertical = options.orientation == NavigationMenuOrientation::Vertical;
    NavigationMenu::with_options(options)
        .aria_label(label)
        .child(
            NavigationMenuList::with_props(())
                .flex()
                .when(vertical, |list| list.flex_col())
                .gap_1()
                .child(section("guides", "Guides", vertical).child(
                    panel().children(GUIDES.map(|(label, description)| link(label, description))),
                ))
                .child(
                    section("components", "Components", vertical).child(
                        panel().children(
                            COMPONENTS[..4]
                                .iter()
                                .map(|(label, description)| link(label, description)),
                        ),
                    ),
                )
                .child(
                    NavigationMenuItem::with_props(NavigationMenuItemProps::default()).child(
                        NavigationMenuLink::with_props(NavigationMenuLinkProps::default())
                            .px_2()
                            .py_1()
                            .child("Docs"),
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

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    menu(
        NavigationMenuOptions {
            orientation: NavigationMenuOrientation::Vertical,
            ..Default::default()
        },
        "Sidebar",
    )
}
