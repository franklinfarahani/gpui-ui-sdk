use crate::shared::styles;
use gpui::{App, Window, div, prelude::*, px};
use gpui_ui_sdk::navigation_menu::*;

type Page = (&'static str, &'static str);

const GETTING_STARTED: [Page; 4] = [
    (
        "ui-sdk",
        "Accessible components for React, Vue, Svelte, Solid and Web Components.",
    ),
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
pub(super) const COMPONENTS: [Page; 6] = [
    (
        "Alert Dialog",
        "Asks for a decision before anything else on the page can be used.",
    ),
    (
        "Hover Card",
        "A preview of what a link points to, for people who pause on it.",
    ),
    ("Progress", "Shows how far along a task is, like an upload."),
    (
        "Scroll Area",
        "Scrolls its content with scrollbars you can style.",
    ),
    (
        "Tabs",
        "Shows one panel of content at a time, picked from a list of tabs.",
    ),
    (
        "Tooltip",
        "A short label for a control, shown on hover or keyboard focus.",
    ),
];

fn section(value: &'static str, label: &'static str) -> NavigationMenuItem {
    let colors = styles::colors();
    NavigationMenuItem::with_props(NavigationMenuItemProps {
        value: Some(value.into()),
    })
    .child(
        NavigationMenuTrigger::with_props(NavigationMenuTriggerProps::default())
            .child(format!("{label} ⌄"))
            .render(move |props, state, _, _| {
                props.apply(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .when(state.open, |trigger| trigger.bg(colors.surface_2)),
                )
            }),
    )
}

pub(super) fn panel() -> NavigationMenuContent {
    let colors = styles::colors();
    NavigationMenuContent::with_props(NavigationMenuContentProps::default())
        .bg(colors.paper)
        .border_1()
        .border_color(colors.line)
        .rounded_md()
        .p_2()
        .flex()
        .flex_col()
        .gap_1()
        .w(px(300.))
}

pub(super) fn link(label: &'static str, description: &'static str) -> NavigationMenuLink {
    let colors = styles::colors();
    NavigationMenuLink::with_props(NavigationMenuLinkProps::default())
        .rounded_md()
        .p_2()
        .flex()
        .flex_col()
        .hover(move |style| style.bg(colors.surface_2))
        .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(label))
        .child(div().text_sm().text_color(colors.muted).child(description))
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    NavigationMenu::new()
        .aria_label("Main")
        .child(
            NavigationMenuList::with_props(())
                .flex()
                .flex_wrap()
                .gap_1()
                .child(
                    section("getting-started", "Getting started").child(panel().children(
                        GETTING_STARTED.map(|(label, description)| link(label, description)),
                    )),
                )
                .child(
                    section("components", "Components").child(
                        panel().children(
                            COMPONENTS.map(|(label, description)| link(label, description)),
                        ),
                    ),
                )
                .child(
                    section("with-icon", "With Icon").child(
                        panel().children(
                            [
                                ("Backlog", "◯", false),
                                ("To do", "○", false),
                                ("Done", "✓", false),
                                ("All issues", "→", true),
                            ]
                            .map(|(label, icon, mirror)| {
                                NavigationMenuLink::with_props(NavigationMenuLinkProps::default())
                                    .flex()
                                    .gap_2()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .child(
                                        NavigationMenuLinkIcon::with_props(
                                            NavigationMenuLinkIconProps { mirror },
                                        )
                                        .child(icon),
                                    )
                                    .child(label)
                            }),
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
