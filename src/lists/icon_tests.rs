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

#[gpui::test]
fn callback_icons_hide_labeled_artwork_and_pass_through_mirror(cx: &mut TestAppContext) {
    use super::icons::HIDDEN_ICONS;
    use crate::{
        autocomplete::{AutocompleteItemIcon, AutocompleteItemIconProps},
        combobox::{
            Combobox, ComboboxItemIcon, ComboboxOptions, ComboboxSelection, ComboboxValueIcon,
        },
        command::{CommandItemIcon, CommandItemIconProps},
        menu::{MenuItem, MenuItemIcon, MenuItemIconProps, MenuItemState},
        trigger_menu::{TriggerMenuItemIcon, TriggerMenuItemIconProps},
    };
    use gpui::IntoElement;

    struct Icons {
        combo: gpui::Entity<Combobox>,
        mirror: bool,
    }
    impl Render for Icons {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let mirror = self.mirror;
            let graphic = |flag| {
                assert_eq!(mirror, flag);
                div().child(
                    div()
                        .id("graphic")
                        .role(Role::Image)
                        .aria_label("Decoration")
                        .size(px(12.)),
                )
            };
            let item = MenuItemState {
                item: MenuItem::action("next", "Next"),
                highlighted: false,
                expanded: false,
                disabled: false,
                pending: false,
                error: None,
                checked: None,
            };
            let mut menu = MenuItemIconProps::default();
            let mut trigger = TriggerMenuItemIconProps::default();
            let mut command = CommandItemIconProps::default();
            let mut autocomplete = AutocompleteItemIconProps::default();
            let mut combo = ItemIconProps::default();
            if mirror {
                menu.mirror = true;
                trigger.mirror = true;
                command.mirror = true;
                autocomplete.mirror = true;
                combo.mirror = true;
            }
            div()
                .child(
                    MenuItemIcon::bind(&item, menu, |s| graphic(s.mirror).into_any_element())
                        .unwrap(),
                )
                .child(TriggerMenuItemIcon::bind(trigger, |s| {
                    graphic(s.mirror).into_any_element()
                }))
                .child(CommandItemIcon(command).bind(|s| graphic(s.mirror)))
                .child(AutocompleteItemIcon(autocomplete).bind(|s| graphic(s.mirror)))
                .child(ComboboxItemIcon::bind(combo, |s| graphic(s.mirror)))
                .child(
                    ComboboxValueIcon::bind(self.combo.read(cx), |_| Some(graphic(mirror)))
                        .unwrap(),
                )
                .child(self.combo.clone())
        }
    }
    for mirror in [false, true] {
        let (_, view) = cx.add_window_view(|_, cx| Icons {
            combo: cx.new(|cx| {
                let mut options = ComboboxOptions::default();
                options.default_value = Some(ComboboxSelection::Single(Some("next".into())));
                Combobox::new(options, cx)
            }),
            mirror,
        });
        view.simulate_accessibility_activation();
        crate::testing::settle(view);
        HIDDEN_ICONS.with_borrow_mut(|slots| slots.clear());
        view.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(
            HIDDEN_ICONS.take(),
            [
                "autocomplete-item-icon",
                "combobox-item-icon",
                "combobox-value-icon",
                "command-item-icon",
                "menu-item-icon",
                "trigger-menu-item-icon",
            ]
            .into()
        );
    }
}

#[gpui::test]
fn repeated_icons_keep_independent_artwork_state_across_redraws(cx: &mut TestAppContext) {
    use crate::command::CommandItemIcon;
    use std::cell::Cell;

    #[derive(IntoElement)]
    struct Artwork(Rc<Cell<usize>>);
    impl RenderOnce for Artwork {
        fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
            window.use_state(cx, |_, _| self.0.set(self.0.get() + 1));
            div().size(px(10.))
        }
    }

    struct Row(Rc<Cell<usize>>);
    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(
                (0..2).map(|_| {
                    CommandItemIcon::default().bind(|_| div().child(Artwork(self.0.clone())))
                }),
            )
        }
    }

    let mounts = Rc::new(Cell::new(0));
    let (_, view) = cx.add_window_view(|_, _| Row(mounts.clone()));
    view.simulate_accessibility_activation();
    crate::testing::settle(view);
    for _ in 0..2 {
        view.update(|window, _| window.refresh());
        crate::testing::settle(view);
        assert_eq!(mounts.get(), 2);
    }
}
