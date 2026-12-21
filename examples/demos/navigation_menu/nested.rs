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
const GROUPS: [(&str, &str, [&str; 3]); 2] = [
    ("overlays", "Overlays", ["Dialog", "Popover", "Tooltip"]),
    ("forms", "Forms", ["Input", "Select", "Checkbox"]),
];

fn trigger(label: &'static str, end: bool) -> NavigationMenuTrigger {
    let colors = styles::colors();
    NavigationMenuTrigger::with_props(Default::default()).render(move |props, state, _, _| {
        props.apply(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .when(state.open, |button| button.bg(colors.surface_2))
                .child(label)
                .child(if end { "›" } else { "⌄" }),
        )
    })
}
fn panel(props: NavigationMenuContentProps) -> NavigationMenuContent {
    let colors = styles::colors();
    NavigationMenuContent::with_props(props)
        .w(px(260.))
        .p_2()
        .rounded_md()
        .border_1()
        .border_color(colors.line)
        .bg(colors.paper)
        .flex()
        .flex_col()
        .gap_1()
}

pub(crate) fn example(_: &mut Window, _: &mut App) -> impl IntoElement {
    let colors = styles::colors();
    let nested = NavigationMenu::with_options(NavigationMenuOptions {
        orientation: NavigationMenuOrientation::Vertical,
        ..Default::default()
    })
    .id("group-submenu")
    .child(
        NavigationMenuList::with_props(())
            .flex()
            .flex_col()
            .children(GROUPS.map(|(value, title, links)| {
                NavigationMenuItem::with_props(NavigationMenuItemProps {
                    value: Some(value.into()),
                })
                .child(trigger(title, true))
                .child(
                    panel(NavigationMenuContentProps {
                        side_offset: Some(px(9.)),
                        align_offset: Some(px(-5.)),
                        ..Default::default()
                    })
                    .children(links.map(|label| {
                        NavigationMenuLink::with_props(Default::default())
                            .rounded_md()
                            .px_2()
                            .py_1()
                            .hover(move |style| style.bg(colors.surface_2))
                            .child(label)
                    })),
                )
            })),
    );
    NavigationMenu::new()
        .aria_label("Main")
        .child(
            NavigationMenuList::with_props(())
                .flex()
                .gap_2()
                .child(
                    NavigationMenuItem::with_props(NavigationMenuItemProps {
                        value: Some("guides".into()),
                    })
                    .child(trigger("Guides", false))
                    .child(panel(Default::default()).children(GUIDES.map(
                        |(label, description)| {
                            NavigationMenuLink::with_props(Default::default())
                                .flex()
                                .flex_col()
                                .rounded_md()
                                .p_2()
                                .hover(move |style| style.bg(colors.surface_2))
                                .child(label)
                                .child(div().text_sm().text_color(colors.muted).child(description))
                        },
                    ))),
                )
                .child(
                    NavigationMenuItem::with_props(NavigationMenuItemProps {
                        value: Some("components".into()),
                    })
                    .child(trigger("Components", false))
                    .child(panel(Default::default()).child(nested)),
                ),
        )
        .child(NavigationMenuViewport::with_props(
            NavigationMenuViewportProps {
                side_offset: Some(px(8.)),
                ..Default::default()
            },
        ))
}
