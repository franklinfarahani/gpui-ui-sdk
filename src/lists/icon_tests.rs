use super::{ItemIconProps, ItemIconState};
use crate::{
    kernel::PartProps,
    navigation_menu::{
        NavigationMenu, NavigationMenuItem, NavigationMenuLink, NavigationMenuLinkIcon,
        NavigationMenuList,
    },
    tabs::{Tabs, TabsList, TabsTab, TabsTabIcon, TabsTabProps},
    toggle::{Toggle, ToggleIcon},
};
use gpui::{
    App, Context, Div, Render, Role, Stateful, TestAppContext, Window, div, prelude::*, px,
};
use std::{cell::RefCell, collections::HashSet, rc::Rc};

type SeenIcons = HashSet<(&'static str, bool)>;

#[derive(Clone, Default)]
struct IconOwners(Rc<RefCell<SeenIcons>>);

impl IconOwners {
    fn icon(
        &self,
        slot: &'static str,
        mirror: bool,
    ) -> impl FnOnce(PartProps, &ItemIconState, &mut Window, &mut App) -> Stateful<Div> + use<>
    {
        let seen = self.0.clone();
        move |mut props, state, _, _| {
            let attrs = props.attrs_mut();
            assert_eq!(attrs.slot.as_deref(), Some(slot));
            assert!(attrs.hidden, "{slot}");
            assert_eq!(attrs.role, Some(Role::Group), "{slot}");
            assert_eq!(state.mirror, mirror, "{slot}");
            seen.borrow_mut().insert((slot, mirror));
            props.apply(
                div().child(
                    div()
                        .id("graphic")
                        .role(Role::Image)
                        .aria_label("Decoration")
                        .size(px(12.)),
                ),
            )
        }
    }
}

impl Render for IconOwners {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        let specs = [
            (ItemIconProps::default(), false),
            (ItemIconProps { mirror: true }, true),
        ];
        div()
            .flex()
            .flex_col()
            .children(specs.map(|(props, mirror)| {
                div()
                    .id(("icon-owners", usize::from(mirror)))
                    .flex()
                    .child(
                        Tabs::new().child(
                            TabsList::with_props(()).child(
                                TabsTab::with_props(TabsTabProps {
                                    value: "tab".into(),
                                    ..Default::default()
                                })
                                .aria_label("Tab")
                                .child(
                                    TabsTabIcon::with_props(props)
                                        .render(self.icon("tabs-tab-icon", mirror)),
                                ),
                            ),
                        ),
                    )
                    .child(Toggle::new().aria_label("Toggle").child(
                        ToggleIcon::with_props(props).render(self.icon("toggle-icon", mirror)),
                    ))
                    .child(
                        NavigationMenu::new().child(
                            NavigationMenuList::with_props(()).child(
                                NavigationMenuItem::with_props(Default::default()).child(
                                    NavigationMenuLink::with_props(Default::default())
                                        .aria_label("Link")
                                        .child(NavigationMenuLinkIcon::with_props(props).render(
                                            self.icon("navigation-menu-link-icon", mirror),
                                        )),
                                ),
                            ),
                        ),
                    )
            }))
    }
}

#[gpui::test]
fn tab_toggle_and_navigation_icons_hide_decoration_and_project_mirror(cx: &mut TestAppContext) {
    let icons = IconOwners::default();
    let (_, cx) = cx.add_window_view(|_, _| icons.clone());
    cx.simulate_accessibility_activation();
    crate::testing::settle(cx);
    let seen = icons.0.borrow();
    for slot in ["tabs-tab-icon", "toggle-icon", "navigation-menu-link-icon"] {
        for mirror in [false, true] {
            assert!(
                seen.contains(&(slot, mirror)),
                "missing {slot} with mirror={mirror}"
            );
        }
    }
}
