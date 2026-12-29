use crate::{
    menu::{
        Menu, MenuContent, MenuContentProps, MenuController, MenuItem, MenuOpenOptions,
        MenuOptions, create_menu_controller,
    },
    popups::Presentation,
    testing::{Mounted, mount},
};
use gpui::{Styled, TestAppContext, VisualContext, div, point, px};
use std::time::Duration;

struct Tree {
    view: Mounted<Menu>,
    root: MenuController,
    child: MenuController,
    grandchild: MenuController,
    sibling: MenuController,
}

fn fixture(cx: &mut TestAppContext, presentation: Presentation, exit_ms: u64, keep: bool) -> Tree {
    let root = create_menu_controller();
    let duration = Duration::from_millis(exit_ms);
    let submenu = |key| {
        MenuItem::submenu(key, key, vec![MenuItem::action("save", "Save").into()])
            .submenu_exit_duration(duration)
    };
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                items: vec![
                    MenuItem::submenu("more", "More", vec![submenu("next").into()])
                        .submenu_exit_duration(duration)
                        .into(),
                    submenu("other").into(),
                ],
                controller: Some(root.clone()),
                presentation,
                exit_duration: Duration::from_millis(exit_ms),
                ..Default::default()
            },
            window,
            cx,
        )
        .content(MenuContent::new(
            MenuContentProps {
                keep_mounted: keep,
                ..Default::default()
            },
            |_| div().w(px(140.)),
        ))
    });
    view.context().update(|window, _| window.activate_window());
    view.settle();
    let child = view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap());
    let grandchild = view.read(|_, _, cx| root.submenu(&["File", "more", "next"], cx).unwrap());
    let sibling = view.read(|_, _, cx| root.submenu(&["File", "other"], cx).unwrap());
    Tree {
        view,
        root,
        child,
        grandchild,
        sibling,
    }
}

fn open(view: &mut Mounted<Menu>, controller: &MenuController) {
    view.context()
        .update(|window, cx| drop(controller.open(Default::default(), window, cx)));
    view.settle();
}

#[gpui::test]
fn only_the_panel_and_its_ancestors_contain_a_point(cx: &mut TestAppContext) {
    let Tree {
        mut view,
        root,
        child,
        grandchild,
        sibling,
    } = fixture(cx, Presentation::Popover, 0, false);
    open(&mut view, &root);
    open(&mut view, &child);
    open(&mut view, &grandchild);
    view.read(|_, _, cx| {
        let panels = [&root, &child, &grandchild];
        for (depth, panel) in panels.iter().enumerate() {
            let center = panel.popup_element(cx).unwrap().bounds.center();
            for (scope, controller) in panels.iter().enumerate() {
                assert_eq!(
                    controller.tree_contains(center, cx),
                    scope <= depth,
                    "{scope} vs {depth}"
                );
            }
            assert!(!sibling.tree_contains(center, cx));
            let trigger = panel.trigger_element(cx).unwrap().bounds;
            assert_eq!(panel.anchor(), Some(trigger));
            assert!(!panel.tree_contains(trigger.center(), cx));
        }
    });
    view.context().update(|window, cx| {
        drop(sibling.open(Default::default(), window, cx));
        assert!(sibling.is_open());
        // The previous occupant at this depth cannot supply a measurement.
        assert!(sibling.popup_element(cx).is_none());
        assert!(grandchild.trigger_element(cx).is_none());
        assert!(grandchild.anchor().is_none());
    });
    view.settle();
    view.read(|_, _, cx| {
        let point = sibling.popup_element(cx).unwrap().bounds.center();
        assert!(root.tree_contains(point, cx));
        assert!(sibling.tree_contains(point, cx));
        assert!(!child.tree_contains(point, cx));
        assert!(!grandchild.tree_contains(point, cx));
        assert!(child.trigger_element(cx).is_some());
        assert!(grandchild.trigger_element(cx).is_none());
        assert!(grandchild.anchor().is_none());
    });
}

#[gpui::test]
fn grandchild_loses_its_virtual_anchor_when_parent_content_unmounts(cx: &mut TestAppContext) {
    let Tree {
        mut view,
        root,
        child,
        grandchild,
        ..
    } = fixture(cx, Presentation::Popover, 0, false);
    open(&mut view, &root);
    open(&mut view, &child);
    let anchor = point(px(333.), px(140.));
    view.context().update(|window, cx| {
        drop(grandchild.open(
            MenuOpenOptions {
                anchor: Some(anchor.into()),
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    view.settle();
    view.context().update(|_, cx| {
        assert_eq!(grandchild.anchor().unwrap().origin, anchor);
        assert!(root.hide(cx));
        assert!(child.trigger_element(cx).is_none());
        assert!(child.anchor().is_none());
        assert!(grandchild.trigger_element(cx).is_none());
        assert!(grandchild.anchor().is_none());
    });
    view.settle();
    open(&mut view, &root);
    view.context().update(|window, cx| {
        root.focus_trigger(window, cx);
        let button = root.trigger_element(cx).unwrap().focus;
        assert!(button.is_focused(window));
        grandchild.focus_trigger(window, cx);
        assert!(button.is_focused(window));
        grandchild.focus_trigger_item(window, cx);
        assert!(button.is_focused(window));
        child.focus_trigger(window, cx);
        assert!(child.trigger_element(cx).unwrap().focus.is_focused(window));
    });
}

#[gpui::test]
fn mounted_tracks_open_and_retained_surfaces_across_reopen(cx: &mut TestAppContext) {
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        for keep in [false, true] {
            let Tree {
                mut view,
                root,
                child,
                sibling,
                ..
            } = fixture(cx, presentation, 300, keep);
            assert!(root.id().is_some());
            assert!(!root.is_mounted());
            assert!(!child.is_mounted());
            open(&mut view, &root);
            assert!(root.is_mounted());
            assert!(!child.is_mounted());
            view.context().update(|window, cx| {
                drop(child.open(Default::default(), window, cx));
                assert!(child.is_mounted());
                assert!(child.popup_element(cx).is_none());
                let inline = presentation == Presentation::Sheet;
                assert_eq!(sibling.trigger_element(cx).is_none(), inline);
                assert_eq!(sibling.anchor().is_none(), inline);
            });
            view.settle();
            let at = view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds.center());
            assert!(child.is_mounted());
            assert!(view.context().update(|_, cx| root.hide(cx)));
            view.settle();
            let popover = presentation == Presentation::Popover;
            view.read(|_, _, cx| {
                assert!(root.is_mounted() && !root.is_open());
                assert!(root.popup_element(cx).is_some());
                assert_eq!(child.is_mounted(), popover);
                assert_eq!(child.popup_element(cx).is_some(), popover);
                assert_eq!(child.tree_contains(at, cx), popover);
                assert!(!sibling.is_mounted());
                assert!(!sibling.tree_contains(at, cx));
                assert_eq!(
                    child.anchor(),
                    Some(child.trigger_element(cx).unwrap().bounds)
                );
            });
            open(&mut view, &root);
            assert_eq!(child.is_mounted(), popover);
            view.read(|_, _, cx| {
                assert_eq!(child.popup_element(cx).is_some(), popover);
                assert_eq!(child.tree_contains(at, cx), popover);
            });
            view.context()
                .executor()
                .advance_clock(Duration::from_millis(300));
            view.settle();
            assert!(root.is_mounted());
            assert!(view.context().update(|_, cx| root.hide(cx)));
            view.context()
                .executor()
                .advance_clock(Duration::from_millis(300));
            view.settle();
            assert!(!root.is_mounted());
            view.read(|_, _, cx| {
                assert!(root.popup_element(cx).is_none());
                assert!(child.trigger_element(cx).is_none());
                assert!(child.anchor().is_none());
                assert!(!root.tree_contains(at, cx));
            });
        }
    }
}

#[gpui::test]
fn focusing_an_ancestor_opener_preserves_the_descendants_until_a_switch(cx: &mut TestAppContext) {
    let Tree {
        mut view,
        root,
        child,
        grandchild,
        sibling,
    } = fixture(cx, Presentation::Popover, 0, false);
    open(&mut view, &root);
    open(&mut view, &child);
    open(&mut view, &grandchild);
    view.context()
        .update(|window, cx| child.focus_trigger_item(window, cx));
    view.settle();
    view.read(|menu, window, cx| {
        assert_eq!(menu.highlighted().unwrap().value, "more");
        assert!(child.trigger_element(cx).unwrap().focus.is_focused(window));
        assert!(grandchild.is_open());
        assert!(grandchild.popup_element(cx).is_some());
    });
    view.keys("right");
    view.settle();
    view.read(|menu, _, _| assert_eq!(menu.highlighted().unwrap().value, "next"));
    view.context()
        .update(|window, cx| sibling.focus_trigger_item(window, cx));
    view.settle();
    view.read(|menu, _, cx| {
        assert_eq!(menu.highlighted().unwrap().value, "other");
        assert!(!child.is_mounted() && !grandchild.is_mounted());
        assert!(grandchild.trigger_element(cx).is_none());
        assert!(!sibling.is_open());
    });
    open(&mut view, &child);
    open(&mut view, &grandchild);
    view.context()
        .update(|window, cx| child.focus_trigger_item(window, cx));
    view.keys("down");
    view.settle();
    view.read(|menu, _, _| {
        assert_eq!(menu.highlighted().unwrap().value, "other");
        assert!(!child.is_open() && !grandchild.is_open());
    });
}

#[gpui::test]
fn content_placement_does_not_replace_the_controllers_trigger_anchor(cx: &mut TestAppContext) {
    let placement = point(px(275.), px(150.));
    for detached in [false, true] {
        let root = create_menu_controller();
        let mut view = mount(cx, |window, cx| {
            let menu = Menu::from_options(
                "File",
                MenuOptions {
                    items: vec![MenuItem::action("save", "Save").into()],
                    controller: Some(root.clone()),
                    ..Default::default()
                },
                window,
                cx,
            )
            .content(MenuContent::new(
                MenuContentProps {
                    anchor: Some(placement.into()),
                    ..Default::default()
                },
                |_| div().w(px(140.)),
            ));
            if detached {
                menu.external_triggers()
            } else {
                menu
            }
        });
        open(&mut view, &root);
        view.read(|_, _, cx| {
            let trigger = root.trigger_element(cx);
            assert_eq!(trigger.is_none(), detached);
            assert_eq!(root.anchor(), trigger.map(|part| part.bounds));
            assert_eq!(root.popup_element(cx).unwrap().bounds.left(), placement.x);
        });
        let replacement = point(px(120.), px(80.));
        view.context().update(|window, cx| {
            assert!(root.hide(cx));
            drop(root.open(
                MenuOpenOptions {
                    anchor: Some(replacement.into()),
                    ..Default::default()
                },
                window,
                cx,
            ));
        });
        view.settle();
        view.read(|_, _, cx| {
            assert_eq!(root.anchor().unwrap().origin, replacement);
            assert_eq!(root.popup_element(cx).unwrap().bounds.left(), replacement.x);
        });
    }
}

#[gpui::test]
fn a_redraw_keeps_the_last_trigger_measurement_available_to_renderers(cx: &mut TestAppContext) {
    use std::{
        cell::{Cell, OnceCell},
        rc::Rc,
    };
    let root = create_menu_controller();
    let child = Rc::new(OnceCell::<MenuController>::new());
    let seen = Rc::new(Cell::new(None));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                items: vec![MenuItem::submenu("more", "More", vec![]).into()],
                controller: Some(root.clone()),
                ..Default::default()
            },
            window,
            cx,
        )
        .content(MenuContent::new(Default::default(), {
            let child = child.clone();
            let seen = seen.clone();
            move |_| {
                seen.set(child.get().and_then(MenuController::anchor));
                div().w(px(140.))
            }
        }))
    });
    child
        .set(view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap()))
        .unwrap();
    open(&mut view, &root);
    let trigger = child.get().unwrap().anchor().unwrap();
    view.settle();
    assert_eq!(seen.get(), Some(trigger));
}

#[gpui::test]
fn an_unmeasurable_replacement_anchor_keeps_the_placed_panel(cx: &mut TestAppContext) {
    let Tree {
        mut view,
        root,
        child,
        ..
    } = fixture(cx, Presentation::Popover, 200, false);
    open(&mut view, &root);
    let opener = view.read(|_, _, cx| child.trigger_element(cx).unwrap().bounds);
    assert_eq!(view.part("menu-item-2"), Some(opener.center()));
    let original = view.read(|_, _, cx| root.popup_element(cx).unwrap().bounds.center());
    assert!(view.read(|_, _, cx| root.tree_contains(original, cx)));
    view.context().update(|window, cx| {
        let unbound = crate::kernel::Parts::default().ensure("anchor", &"alternate".into(), cx);
        drop(root.open(
            MenuOpenOptions {
                anchor: Some(unbound.into()),
                payload: Some(Some("moved".into())),
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    view.settle();
    view.read(|_, _, cx| {
        assert!(root.is_mounted());
        assert!(root.anchor().is_none());
        assert_eq!(root.popup_element(cx).unwrap().bounds.center(), original);
        assert!(root.tree_contains(original, cx));
        assert_eq!(child.trigger_element(cx).unwrap().bounds, opener);
    });
    // The controller cache alone cannot prove that the panel was painted.
    assert!(view.part("menu-item-2").is_some());
    assert!(view.context().update(|_, cx| root.hide(cx)));
    assert!(root.is_mounted());
    view.context()
        .executor()
        .advance_clock(Duration::from_millis(250));
    view.settle();
    assert!(!root.is_mounted());
}

#[gpui::test]
fn concurrent_subtrees_keep_separate_hit_regions_and_exit_together(cx: &mut TestAppContext) {
    let Tree {
        mut view,
        root,
        child,
        grandchild,
        sibling,
    } = fixture(cx, Presentation::Popover, 300, false);
    open(&mut view, &root);
    open(&mut view, &child);
    open(&mut view, &grandchild);
    let before = view.read(|_, _, cx| grandchild.popup_element(cx).unwrap().bounds);
    view.root().clone().update(view.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(&["File", "other"], true, cx));
    });
    view.settle();
    let check = |view: &mut Mounted<Menu>| {
        view.read(|_, _, cx| {
            let other = sibling.popup_element(cx).unwrap().bounds.center();
            assert_eq!(grandchild.popup_element(cx).unwrap().bounds, before);
            assert!(root.tree_contains(other, cx) && root.tree_contains(before.center(), cx));
            assert!(child.tree_contains(before.center(), cx));
            assert!(!child.tree_contains(other, cx));
            assert!(!grandchild.tree_contains(other, cx));
            assert!(!sibling.tree_contains(before.center(), cx));
        });
    };
    check(&mut view);
    assert!(view.context().update(|_, cx| root.hide(cx)));
    view.settle();
    check(&mut view);
    view.context()
        .executor()
        .advance_clock(Duration::from_millis(300));
    view.settle();
    view.read(|_, _, cx| {
        for controller in [&root, &child, &grandchild, &sibling] {
            assert!(controller.popup_element(cx).is_none());
        }
    });
}

#[gpui::test]
fn taking_control_of_an_open_popover_keeps_its_existing_subtree(cx: &mut TestAppContext) {
    let Tree {
        mut view,
        root,
        child,
        grandchild,
        ..
    } = fixture(cx, Presentation::Popover, 0, false);
    open(&mut view, &root);
    open(&mut view, &child);
    open(&mut view, &grandchild);
    view.root().clone().update(view.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(&["File", "more"], true, cx));
        assert_eq!(menu.trail.len(), 2);
    });
    view.settle();
    view.read(|menu, _, cx| {
        assert!(grandchild.popup_element(cx).is_some());
        assert_eq!(menu.highlighted().unwrap().label.as_ref(), "Save");
    });
}

#[gpui::test]
fn a_child_controller_can_open_in_an_exiting_sheet_without_moving_focus(cx: &mut TestAppContext) {
    let Tree {
        mut view,
        root,
        child,
        ..
    } = fixture(cx, Presentation::Sheet, 500, false);
    open(&mut view, &root);
    assert!(view.context().update(|_, cx| root.hide(cx)));
    view.settle();
    open(&mut view, &child);
    view.read(|_, w, cx| {
        assert!(!root.is_open() && root.is_mounted());
        assert!(child.is_open() && child.popup_element(cx).is_some());
        assert!(root.trigger_element(cx).unwrap().focus.is_focused(w));
    });
    assert!(view.context().update(|_, cx| child.hide(cx)));
    view.settle();
    view.read(|_, w, cx| {
        assert!(!child.is_mounted() && child.popup_element(cx).is_none());
        assert!(root.trigger_element(cx).unwrap().focus.is_focused(w));
    });
}

#[gpui::test]
fn a_late_popover_follows_its_restored_opener_while_parent_exit_remains_inert(
    cx: &mut TestAppContext,
) {
    use crate::menu::MenuParts;
    use gpui::{Modifiers, prelude::FluentBuilder};
    use std::{cell::Cell, rc::Rc};

    let root = create_menu_controller();
    let hide_opener = Rc::new(Cell::new(true));
    let selections = Rc::new(Cell::new(0));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(root.clone()),
                open: Some(true),
                items: vec![
                    MenuItem::submenu(
                        "more",
                        "More",
                        vec![MenuItem::action("save", "Save").into()],
                    )
                    .into(),
                ],
                exit_duration: Duration::from_millis(500),
                on_action: Some(Rc::new({
                    let selections = selections.clone();
                    move |value, _| {
                        assert_eq!(value.as_ref(), "save");
                        selections.set(selections.get() + 1);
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
                let hide_opener = hide_opener.clone();
                move |state| {
                    div()
                        .h(px(26.))
                        .when(hide_opener.get() && state.item.value == "more", |row| {
                            row.hidden()
                        })
                }
            }),
            ..Default::default()
        })
        .content(MenuContent::new(
            MenuContentProps {
                collision_padding: Some(px(0.)),
                ..Default::default()
            },
            |state| {
                div()
                    .w(px(120.))
                    .when(!state.nested, |root| root.min_h(px(60.)))
            },
        ))
    });
    view.context().update(|window, _| window.activate_window());
    view.settle();
    let menu = view.root().clone();
    let path = &["File", "more"];
    let child = view.read(|_, _, cx| root.submenu(path, cx).unwrap());
    menu.update(view.context(), |menu, cx| {
        menu.set_controlled_open(false, cx)
    });
    view.settle();
    assert!(!root.is_open() && root.is_mounted());
    menu.update(view.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(path, true, cx));
    });
    view.settle();
    assert!(child.is_open() && child.is_mounted());
    assert_eq!(child.anchor(), None);
    view.read(|_, _, cx| {
        let surface = child.popup_element(cx).expect("late popover was placed");
        assert_eq!(surface.bounds.origin, point(px(0.), px(0.)));
        assert!(surface.bounds.size.height > px(0.));
    });

    hide_opener.set(false);
    menu.update(view.context(), |_, cx| cx.notify());
    view.settle();
    let bounds = view.read(|_, _, cx| {
        let anchor = child.trigger_element(cx).unwrap().bounds;
        let bounds = child.popup_element(cx).unwrap().bounds;
        assert_eq!(child.anchor(), Some(anchor));
        assert_eq!(bounds.left(), anchor.right());
        assert_eq!(bounds.top(), anchor.top());
        bounds
    });
    view.click(bounds.center(), Modifiers::default());
    view.settle();
    assert_eq!(selections.get(), 0);
    assert!(child.is_open());

    menu.update(view.context(), |menu, cx| {
        menu.set_controlled_open(true, cx)
    });
    view.settle();
    let action = view.part("menu-item-0").expect("action after reversal");
    assert!(bounds.contains(&action));
    view.click(action, Modifiers::default());
    view.settle();
    assert_eq!(selections.get(), 1);
}

#[gpui::test]
fn a_scrolled_sheet_keeps_the_held_child_in_place_during_exit(cx: &mut TestAppContext) {
    let root = create_menu_controller();
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(root.clone()),
                presentation: Presentation::Sheet,
                items: vec![
                    MenuItem::submenu(
                        "more",
                        "More",
                        (0..60)
                            .map(|i| MenuItem::action(i.to_string(), format!("Item {i}")).into())
                            .collect(),
                    )
                    .into(),
                ],
                exit_duration: Duration::from_millis(500),
                ..Default::default()
            },
            window,
            cx,
        )
    });
    view.context().update(|w, _| w.activate_window());
    view.settle();
    open(&mut view, &root);
    let child = view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap());
    view.root().clone().update(view.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(&["File", "more"], true, cx));
    });
    view.context().update(|w, cx| {
        drop(child.open(
            MenuOpenOptions {
                focus: crate::menu::MenuInitialFocus::Last,
                ..Default::default()
            },
            w,
            cx,
        ))
    });
    view.settle();
    let before = view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds);
    assert!(before.top() < px(0.));
    assert!(view.context().update(|_, cx| root.hide(cx)));
    view.settle();
    view.read(|_, _, cx| assert_eq!(child.popup_element(cx).unwrap().bounds, before));
}

#[gpui::test]
fn held_popovers_follow_scroll_and_resize_until_their_branch_leaves(cx: &mut TestAppContext) {
    use crate::menu::MenuParts;
    use std::{cell::Cell, rc::Rc};

    for keep in [false, true] {
        let root = create_menu_controller();
        let width = Rc::new(Cell::new(px(112.)));
        let mut view = mount(cx, |window, cx| {
            let next = MenuItem::submenu(
                "next",
                "Next",
                vec![MenuItem::action("save", "Save").into()],
            );
            let more =
                MenuItem::submenu("more", "More", vec![next.into()]).submenu_keep_mounted(keep);
            Menu::from_options(
                "File",
                MenuOptions {
                    items: vec![
                        MenuItem::action("first", "First").into(),
                        more.into(),
                        MenuItem::action("last", "Last").into(),
                    ],
                    controller: Some(root.clone()),
                    open: Some(true),
                    exit_duration: Duration::from_millis(500),
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(MenuParts {
                item: Rc::new(|_| div().h(px(30.))),
                ..Default::default()
            })
            .content(MenuContent::new(Default::default(), {
                let width = width.clone();
                move |state| {
                    if state.nested {
                        div().w(width.get())
                    } else {
                        div().w(px(100.)).h(px(60.))
                    }
                }
            }))
        });
        let more = &["File", "more"];
        let next = &["File", "more", "next"];
        let (child, grand) = view.read(|_, _, cx| {
            (
                root.submenu(more, cx).unwrap(),
                root.submenu(next, cx).unwrap(),
            )
        });
        let menu = view.root().clone();
        let write = |view: &mut Mounted<Menu>, open| {
            menu.update(view.context(), |menu, cx| {
                assert!(menu.set_controlled_submenu_open(more, open, cx))
            });
            view.settle();
        };
        write(&mut view, true);
        menu.update(view.context(), |menu, cx| {
            assert!(menu.set_controlled_submenu_open(next, true, cx));
            menu.scroll[&menu.panel_anchor(super::Root)].set_offset(point(px(0.), px(-10.)));
        });
        view.settle();
        let boxes = |view: &mut Mounted<Menu>| {
            view.read(|_, _, cx| {
                [&child, &grand].map(|controller| {
                    let trigger = controller.trigger_element(cx).unwrap().bounds;
                    let popup = controller.popup_element(cx).unwrap().bounds;
                    assert_eq!(controller.anchor(), Some(trigger));
                    assert_eq!(popup.left(), trigger.right());
                    assert_eq!(popup.top(), trigger.top());
                    popup
                })
            })
        };
        let before = boxes(&mut view);
        menu.update(view.context(), |menu, cx| {
            menu.set_controlled_open(false, cx)
        });
        view.settle();
        assert_eq!(boxes(&mut view), before);
        width.set(px(132.));
        menu.update(view.context(), |menu, cx| {
            menu.scroll[&menu.panel_anchor(super::Root)].set_offset(point(px(0.), px(-25.)));
            cx.notify();
        });
        view.settle();
        let moved = boxes(&mut view);
        assert_eq!(moved[0].top(), before[0].top() - px(15.));
        assert_eq!(moved[1].left(), before[1].left() + px(20.));
        assert_eq!(view.context().debug_bounds("menu-exit-2"), Some(moved[1]));
        write(&mut view, false);
        assert!(!child.is_mounted());
        assert_eq!(grand.is_open(), keep);
        view.read(|_, _, cx| {
            assert!(child.popup_element(cx).is_none());
            assert!(grand.popup_element(cx).is_none());
            assert!(grand.trigger_element(cx).is_none());
            assert!(!root.tree_contains(moved[1].center(), cx));
        });
        write(&mut view, true);
        assert_eq!(boxes(&mut view), moved);
        view.context()
            .executor()
            .advance_clock(Duration::from_millis(550));
        view.settle();
        assert!(!root.is_mounted() && !child.is_mounted() && !grand.is_mounted());
    }
}

#[gpui::test]
fn a_grandchild_can_open_on_a_closed_fading_parent_until_its_anchor_leaves(
    cx: &mut TestAppContext,
) {
    use crate::menu::MenuOpenChangeReason;
    use std::{cell::RefCell, rc::Rc};

    for keep in [false, true] {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let root = create_menu_controller();
        let mut view = mount(cx, |window, cx| {
            let next = MenuItem::submenu(
                "next",
                "Next",
                vec![MenuItem::action("save", "Save").into()],
            )
            .on_submenu_open_change({
                let requests = requests.clone();
                move |open, details| {
                    assert!(!open);
                    requests.borrow_mut().push(details.reason);
                }
            });
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(root.clone()),
                    items: vec![
                        MenuItem::submenu("more", "More", vec![next.into()])
                            .submenu_exit_duration(Duration::from_millis(500))
                            .submenu_keep_mounted(keep)
                            .into(),
                    ],
                    exit_duration: Duration::from_millis(500),
                    ..Default::default()
                },
                window,
                cx,
            )
            .content(MenuContent::new(
                MenuContentProps {
                    keep_mounted: true,
                    ..Default::default()
                },
                |_| div().w(px(100.)),
            ))
        });
        open(&mut view, &root);
        let path = &["File", "more", "next"];
        let (child, grand) = view.read(|_, _, cx| {
            (
                root.submenu(&["File", "more"], cx).unwrap(),
                root.submenu(path, cx).unwrap(),
            )
        });
        open(&mut view, &child);
        assert!(view.context().update(|_, cx| root.hide(cx)));
        view.settle();
        assert!(!child.is_open() && child.is_mounted());
        view.root().clone().update(view.context(), |menu, cx| {
            assert!(menu.set_controlled_submenu_open(path, true, cx))
        });
        view.settle();
        let at = view.part("menu-exit-2").unwrap();
        view.read(|_, _, cx| assert!(grand.popup_element(cx).unwrap().bounds.contains(&at)));
        assert!(requests.borrow().is_empty());
        view.context()
            .executor()
            .advance_clock(Duration::from_millis(550));
        view.settle();
        assert_eq!(requests.take(), [MenuOpenChangeReason::AnchorHidden]);
        assert_eq!(grand.is_open(), keep);
        view.read(|_, _, cx| assert!(grand.popup_element(cx).is_none()));
    }
}

#[cfg(debug_assertions)]
#[gpui::test]
fn a_middle_popover_finishes_its_motion_while_the_root_keeps_exiting(cx: &mut TestAppContext) {
    use std::{cell::Cell, rc::Rc};

    let root = create_menu_controller();
    let middle_state = Rc::new(Cell::new(None));
    let state = middle_state.clone();
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(root.clone()),
                items: vec![
                    MenuItem::submenu(
                        "more",
                        "More",
                        vec![
                            MenuItem::submenu(
                                "next",
                                "Next",
                                vec![MenuItem::action("save", "Save").into()],
                            )
                            .into(),
                        ],
                    )
                    .submenu_exit_duration(Duration::from_millis(150))
                    .into(),
                ],
                presentation: Presentation::Popover,
                exit_duration: Duration::from_millis(500),
                ..Default::default()
            },
            window,
            cx,
        )
        .content(MenuContent::new(MenuContentProps::default(), move |part| {
            if part.depth == 1 {
                state.set(Some((part.open, part.modality)));
            }
            div().w(px(100.))
        }))
    });
    let menu = view.root().clone();
    let more = &["File", "more"];
    let next = &["File", "more", "next"];
    let (middle, grand) = view.read(|_, _, cx| {
        (
            root.submenu(more, cx).unwrap(),
            root.submenu(next, cx).unwrap(),
        )
    });
    view.context().focus(&menu);
    view.context().simulate_keystrokes("down right right");
    view.settle();
    assert_eq!(middle_state.get(), Some((true, Some("keyboard"))));
    menu.update(view.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(more, true, cx));
        assert!(menu.set_controlled_submenu_open(next, true, cx));
        menu.set_controlled_open(false, cx);
    });
    view.settle();
    assert!(middle.is_open() && grand.is_open());
    let middle_bounds = view.part("menu-exit-1").unwrap();
    let grand_bounds = view.part("menu-exit-2").unwrap();
    menu.update(view.context(), |menu, cx| {
        assert!(menu.set_controlled_submenu_open(more, false, cx));
    });
    view.settle();
    assert!(!root.is_open() && root.is_mounted());
    assert!(!middle.is_open() && middle.is_mounted());
    assert!(grand.is_open());
    assert_eq!(middle_state.get(), Some((false, Some("keyboard"))));
    assert_eq!(view.part("menu-exit-1"), Some(middle_bounds));
    assert_eq!(view.part("menu-exit-2"), Some(grand_bounds));
    view.read(|menu, window, cx| assert!(menu.inline_trigger(cx).is_focused(window)));

    view.context()
        .executor()
        .advance_clock(Duration::from_millis(150));
    view.settle();
    assert!(root.is_mounted());
    assert!(!middle.is_mounted() && !grand.is_mounted());
    assert!(view.part("menu-exit-1").is_none());
    assert!(view.part("menu-exit-2").is_none());
}

#[gpui::test]
fn an_exiting_modal_submenu_shields_parent_dismissal_until_completion(cx: &mut TestAppContext) {
    use crate::menubar::MenubarModal;
    use gpui::MouseButton;

    for modal in [MenubarModal::None, MenubarModal::Full] {
        let root = create_menu_controller();
        let mut view = mount(cx, |window, cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(root.clone()),
                    items: vec![
                        MenuItem::submenu(
                            "more",
                            "More",
                            vec![MenuItem::action("save", "Save").into()],
                        )
                        .submenu_exit_duration(Duration::from_millis(150))
                        .into(),
                    ],
                    modal: Some(modal),
                    presentation: Presentation::Popover,
                    ..Default::default()
                },
                window,
                cx,
            )
        });
        open(&mut view, &root);
        let child = view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap());
        open(&mut view, &child);
        assert!(view.context().update(|_, cx| child.hide(cx)));
        view.settle();
        assert!(!child.is_open() && child.is_mounted());
        let outside = point(px(500.), px(300.));
        let click_outside = |view: &mut Mounted<Menu>| {
            view.context()
                .simulate_mouse_down(outside, MouseButton::Left, Default::default());
            view.context()
                .simulate_mouse_up(outside, MouseButton::Left, Default::default());
            view.settle();
        };
        click_outside(&mut view);
        assert_eq!(root.is_open(), modal == MenubarModal::Full);
        assert_eq!(child.is_mounted(), modal == MenubarModal::Full);
        view.context()
            .executor()
            .advance_clock(Duration::from_millis(150));
        view.settle();
        assert!(!child.is_mounted());
        if modal == MenubarModal::Full {
            click_outside(&mut view);
            assert!(!root.is_open());
        }
    }
}
