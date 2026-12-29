use crate::{
    menu::{
        Menu, MenuContent, MenuContentProps, MenuInitialFocus, MenuItem, MenuOpenOptions,
        MenuOptions, MenuParts, create_menu_controller,
    },
    popups::Presentation,
    testing::settle,
};
use gpui::{Modifiers, ParentElement, Styled, TestAppContext, VisualTestContext, div, px, size};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

#[gpui::test]
fn retained_submenu_content_follows_its_own_option_and_ancestor_lifetime(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for (keep_root, keep_child) in [(false, false), (false, true), (true, false), (true, true)]
        {
            let root = create_menu_controller();
            let panels = Rc::new(RefCell::new(BTreeMap::new()));
            let child_row = Rc::new(Cell::new(None));
            let painted = Rc::new(Cell::new(None));
            let actions = Rc::new(Cell::new(0));
            let (_, cx) = cx.add_window_view(|window, cx| {
                let entries = vec![MenuItem::action("save", "Save").into()];
                let submenu = if keep_child {
                    MenuItem::sub_trigger("more", "More", entries, Default::default())
                        .submenu_keep_mounted(true)
                } else {
                    MenuItem::submenu("more", "More", entries)
                };
                Menu::from_options(
                    "File",
                    MenuOptions {
                        controller: Some(root.clone()),
                        items: vec![
                            MenuItem::action("root", "Root action").into(),
                            submenu.into(),
                        ],
                        presentation,
                        on_action: Some(Rc::new({
                            let actions = actions.clone();
                            move |value, _| {
                                if value == "save" {
                                    actions.set(actions.get() + 1);
                                }
                                None
                            }
                        })),
                        ..Default::default()
                    },
                    window,
                    cx,
                )
                .parts(MenuParts {
                    item: Rc::new({
                        let child_row = child_row.clone();
                        let painted = painted.clone();
                        move |state| {
                            let row = div().h(px(30.));
                            if state.item.value != "save" {
                                return row.child(state.item.label);
                            }
                            child_row.set(Some(state.highlighted));
                            let painted = painted.clone();
                            row.child(
                                gpui::canvas(
                                    |_, _, _| (),
                                    move |bounds, _, _, _| painted.set(Some(bounds.center())),
                                )
                                .size_full(),
                            )
                        }
                    }),
                    ..Default::default()
                })
                .content(MenuContent::new(
                    MenuContentProps {
                        keep_mounted: keep_root,
                        ..Default::default()
                    },
                    {
                        let panels = panels.clone();
                        move |state| {
                            assert_eq!(state.nested, state.depth > 0);
                            assert_eq!(state.presentation, presentation);
                            assert_eq!(state.open, state.modality.is_some());
                            panels.borrow_mut().insert(state.depth, state.open);
                            div().w(px(140.))
                        }
                    },
                ))
            });
            cx.simulate_resize(size(px(560.), px(500.)));
            settle(cx);
            let child = cx.update(|window, cx| {
                window.activate_window();
                root.submenu(&["File", "more"], cx).unwrap()
            });

            let check = |cx: &mut VisualTestContext, root_open, child_open| {
                panels.take();
                child_row.take();
                painted.take();
                cx.update(|window, cx| window.draw(cx).clear(cx));

                let root_present = root_open || keep_root;
                let child_present = root_present && (child_open || keep_child);
                let expected: BTreeMap<_, _> = [
                    root_present.then_some((0, root_open)),
                    child_present.then_some((1, child_open)),
                ]
                .into_iter()
                .flatten()
                .collect();
                assert_eq!(*panels.borrow(), expected);
                assert_eq!(child_row.get(), child_present.then_some(child_open));
                assert_eq!(painted.get().is_some(), child_open);
                assert_eq!(root.is_mounted(), root_open);
                assert_eq!(child.is_mounted(), child_open);
                cx.update(|_, cx| {
                    assert_eq!(root.popup_element(cx).is_some(), root_open);
                    assert_eq!(child.popup_element(cx).is_some(), child_open);
                    assert_eq!(child.trigger_element(cx).is_some(), root_open);
                });
            };
            let open_child = |cx: &mut VisualTestContext| {
                cx.update(|window, cx| {
                    drop(child.open(
                        MenuOpenOptions {
                            focus: MenuInitialFocus::Last,
                            ..Default::default()
                        },
                        window,
                        cx,
                    ));
                });
                settle(cx);
                check(cx, true, true);
            };
            let open_root = |cx: &mut VisualTestContext| {
                cx.update(|window, cx| drop(root.open(Default::default(), window, cx)));
                settle(cx);
                check(cx, true, false);
            };

            check(cx, false, false);
            open_root(cx);
            open_child(cx);
            assert!(cx.update(|_, cx| child.hide(cx)));
            settle(cx);
            check(cx, true, false);
            open_child(cx);

            let last_row = painted.get().unwrap();
            assert!(cx.update(|_, cx| root.hide(cx)));
            settle(cx);
            check(cx, false, false);
            cx.simulate_click(last_row, Modifiers::none());
            assert_eq!(actions.get(), 0);

            open_root(cx);
            open_child(cx);
            cx.simulate_click(painted.get().unwrap(), Modifiers::none());
            assert_eq!(actions.get(), 1);
        }
    }
}
