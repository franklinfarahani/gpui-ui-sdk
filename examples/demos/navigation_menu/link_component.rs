use crate::shared::{log, styles};
use gpui::{App, Context, Render, WeakEntity, Window, div, prelude::*, px};
use gpui_ui_sdk::navigation_menu::*;

const PAGES: [(&str, &str, &str); 3] = [
    (
        "Introduction",
        "#introduction",
        "Unstyled components with one core for every framework.",
    ),
    (
        "Installation",
        "#installation",
        "Add the package for your framework and render your first part.",
    ),
    (
        "Styling",
        "#styling",
        "Style parts with data attributes, CSS variables and any CSS.",
    ),
];

struct Preview {
    route: &'static str,
}

fn link(
    owner: WeakEntity<Preview>,
    route: &str,
    href: &'static str,
    title: &'static str,
    description: Option<&'static str>,
) -> NavigationMenuLink {
    let colors = styles::colors();
    NavigationMenuLink::with_props(NavigationMenuLinkProps {
        current: route == href,
        ..Default::default()
    })
    .aria_label(title)
    .render(move |props, state, _, _| {
        let panel = div()
            .px_2()
            .py_1()
            .rounded_md()
            .flex()
            .flex_col()
            .when(state.current, |link| link.bg(colors.surface_2))
            .child(title)
            .when_some(description, |link, description| {
                link.child(div().text_sm().text_color(colors.muted).child(description))
            });
        props.apply(panel.id(href).on_click(move |event, _, cx| {
            if !event.modifiers().modified() {
                let _ = owner.update(cx, |preview, cx| {
                    preview.route = href;
                    log(format!("Navigated to {href}"));
                    cx.notify();
                });
            }
        }))
    })
}

impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = styles::colors();
        NavigationMenu::new()
            .aria_label("Docs")
            .child(
                NavigationMenuList::with_props(())
                    .flex()
                    .gap_2()
                    .child(
                        NavigationMenuItem::with_props(NavigationMenuItemProps {
                            value: Some("guides".into()),
                        })
                        .child(
                            NavigationMenuTrigger::with_props(Default::default())
                                .px_2()
                                .py_1()
                                .child("Guides ⌄"),
                        )
                        .child(
                            NavigationMenuContent::with_props(Default::default())
                                .w(px(300.))
                                .p_2()
                                .rounded_md()
                                .border_1()
                                .border_color(colors.line)
                                .bg(colors.paper)
                                .children(PAGES.map(|(title, href, description)| {
                                    link(
                                        cx.weak_entity(),
                                        self.route,
                                        href,
                                        title,
                                        Some(description),
                                    )
                                })),
                        ),
                    )
                    .child(
                        NavigationMenuItem::with_props(NavigationMenuItemProps {
                            value: Some("components".into()),
                        })
                        .child(link(
                            cx.weak_entity(),
                            self.route,
                            "#components",
                            "Components",
                            None,
                        )),
                    ),
            )
            .child(NavigationMenuViewport::with_props(
                NavigationMenuViewportProps {
                    side_offset: Some(px(8.)),
                    ..Default::default()
                },
            ))
    }
}

pub(crate) fn example(window: &mut Window, cx: &mut App) -> impl IntoElement {
    window.use_state(cx, |_, _| Preview {
        route: "#introduction",
    })
}
