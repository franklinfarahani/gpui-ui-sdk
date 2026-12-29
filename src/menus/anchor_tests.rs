use super::*;
use crate::{
    kernel::{PartHandle, Parts},
    menu::{
        MenuArrow, MenuContent, MenuController, MenuOpenOptions, MenuOptions, MenuTrigger,
        create_menu_controller,
    },
    popups::Presentation,
    testing::{Mounted, mount},
};
use gpui::{Render, TestAppContext};

struct Scene<T: Render = Menu> {
    menu: Entity<T>,
    anchors: [Rc<PartHandle>; 2],
    // None detaches a part. A hidden div keeps its part mounted without a box.
    left: [Option<f32>; 2],
    hidden: [bool; 2],
}

impl<T: Render> Render for Scene<T> {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .children(self.anchors.iter().enumerate().filter_map(|(i, anchor)| {
                let x = self.left[i]?;
                let id = ("anchor", i);
                Some(crate::parts::wrap(
                    Scope::default(),
                    div()
                        .id(id)
                        .absolute()
                        .left(px(x))
                        .top(px(80.))
                        .size(px(40.))
                        .when(self.hidden[i], |d| d.hidden()),
                    Some(id.into()),
                    vec![anchor.clone()],
                ))
            }))
            .child(self.menu.clone())
    }
}

fn scene(cx: &mut TestAppContext, options: MenuOptions) -> (Mounted<Scene>, MenuController) {
    let controller = create_menu_controller();
    let mut view = mount(cx, |window, cx| Scene {
        menu: cx.new(|cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(controller.clone()),
                    items: vec![
                        MenuItem::submenu(
                            "more",
                            "More",
                            vec![MenuItem::action("save", "Save").into()],
                        )
                        .into(),
                    ],
                    ..options
                },
                window,
                cx,
            )
            .trigger(
                MenuTrigger::new(Default::default(), |_| div().w(px(80.)).h(px(30.))),
                window,
                cx,
            )
            .content(
                MenuContent::new(Default::default(), |_| div().w(px(120.))).arrow(MenuArrow::new(
                    |_| {
                        div()
                            .size(px(10.))
                            .debug_selector(|| "tip".into())
                            .into_any_element()
                    },
                )),
            )
        }),
        anchors: ["A", "B"].map(|key| Parts::default().ensure("anchor", &key.into(), cx)),
        left: [Some(120.), Some(350.)],
        hidden: [false, true],
    });
    view.context().update(|w, _| w.activate_window());
    view.settle();
    (view, controller)
}

fn change<T: Render>(view: &mut Mounted<Scene<T>>, update: impl FnOnce(&mut Scene<T>)) {
    view.root().clone().update(view.context(), |scene, cx| {
        update(scene);
        cx.notify();
    });
    view.settle();
}

fn follow(view: &mut Mounted<Scene>, menu: &MenuController, index: usize) {
    let anchor = view.read(|s, _, _| s.anchors[index].clone());
    view.context().update(|window, cx| {
        drop(menu.open(
            MenuOpenOptions {
                anchor: Some(anchor.into()),
                payload: Some(Some(if index == 0 { "A" } else { "B" }.into())),
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    view.settle();
}

fn painted(view: &mut Mounted<Scene>, menu: &MenuController) -> [Point<Pixels>; 3] {
    let panel = view.read(|_, _, cx| menu.popup_element(cx).unwrap().bounds);
    let row = view.part("menu-item-1").unwrap();
    assert!(panel.contains(&row));
    [panel.origin, row, view.part("tip").unwrap()]
}

#[gpui::test]
fn placement_retains_the_last_box_and_only_dismisses_for_the_tracked_element(
    cx: &mut TestAppContext,
) {
    for controlled in [false, true] {
        let proposals = Rc::new(Cell::new(0));
        let (mut view, root) = scene(
            cx,
            MenuOptions {
                open: controlled.then_some(false),
                on_open_change: Some(Rc::new({
                    let proposals = proposals.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::AnchorHidden);
                            assert!(details.event.is_none());
                            proposals.set(proposals.get() + 1);
                            if !controlled {
                                details.cancel();
                            }
                        }
                    }
                })),
                ..Default::default()
            },
        );
        follow(&mut view, &root, 0);
        if controlled {
            let menu = view.read(|s, _, _| s.menu.clone());
            menu.update(view.context(), |menu, cx| {
                menu.set_controlled_open(true, cx)
            });
            view.settle();
        }
        let initial = painted(&mut view, &root);
        assert_eq!(initial[0].x, px(120.));
        follow(&mut view, &root, 1);
        assert_eq!(root.anchor(), None);
        assert_eq!(painted(&mut view, &root), initial);
        assert_eq!(proposals.get(), 0);
        change(&mut view, |s| s.hidden[1] = false);
        let moved = painted(&mut view, &root);
        assert_eq!(moved, initial.map(|p| p + point(px(230.), px(0.))));
        change(&mut view, |s| s.left[1] = None);
        assert_eq!(root.anchor(), None);
        assert_eq!(painted(&mut view, &root), moved);
        assert_eq!(proposals.get(), 0);
        change(&mut view, |s| s.left[1] = Some(160.));
        let restored = painted(&mut view, &root);
        assert_eq!(restored[0].x, px(160.));
        let child = view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap());
        view.context()
            .update(|w, cx| drop(child.open(Default::default(), w, cx)));
        view.settle();
        assert!(child.is_open());
        change(&mut view, |s| s.hidden[1] = true);
        view.settle();
        assert_eq!(proposals.get(), 1);
        assert!(root.is_open());
        assert!(!child.is_open());
        assert!(view.read(|_, w, cx| root.popup_element(cx).unwrap().focus.is_focused(w)));
        assert_eq!(painted(&mut view, &root), restored);
        change(&mut view, |s| s.hidden[1] = false);
        change(&mut view, |s| s.hidden[1] = true);
        assert_eq!(proposals.get(), 2);
        assert_eq!(painted(&mut view, &root), restored);
    }
}

#[gpui::test]
fn an_initially_missing_box_places_afresh_on_each_open(cx: &mut TestAppContext) {
    let (mut view, root) = scene(
        cx,
        MenuOptions {
            exit_duration: Duration::from_millis(200),
            ..Default::default()
        },
    );
    change(&mut view, |s| s.left[0] = None);
    follow(&mut view, &root, 0);
    let first = painted(&mut view, &root);
    assert_eq!(first[0], point(px(0.), px(4.)));
    change(&mut view, |s| s.left[0] = Some(250.));
    assert_eq!(painted(&mut view, &root)[0].x, px(250.));
    assert!(view.context().update(|_, cx| root.hide(cx)));
    follow(&mut view, &root, 1);
    assert_eq!(painted(&mut view, &root), first);
    change(&mut view, |s| s.hidden[1] = false);
    assert_eq!(painted(&mut view, &root)[0].x, px(350.));
    assert!(view.context().update(|_, cx| root.hide(cx)));
    view.context()
        .executor()
        .advance_clock(Duration::from_millis(250));
    change(&mut view, |s| s.left[1] = None);
    follow(&mut view, &root, 1);
    assert_eq!(painted(&mut view, &root), first);
}

#[gpui::test]
fn hidden_anchor_closes_only_its_popup_without_trigger_focus_and_sheets_ignore_it(
    cx: &mut TestAppContext,
) {
    use futures_util::FutureExt;
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let (mut view, root) = scene(
            cx,
            MenuOptions {
                presentation,
                ..Default::default()
            },
        );
        let wait = |view: &mut Mounted<Scene>, menu: &MenuController, index: usize| {
            let anchor = view.read(|s, _, _| s.anchors[index].clone());
            let result = view.context().update(|w, cx| {
                menu.open(
                    MenuOpenOptions {
                        anchor: Some(anchor.into()),
                        ..Default::default()
                    },
                    w,
                    cx,
                )
            });
            view.settle();
            result
        };
        follow(&mut view, &root, 0);
        change(&mut view, |s| s.hidden[1] = false);
        let child = view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap());
        let child_result = wait(&mut view, &child, 1);
        let row = view.part("menu-item-0").unwrap();
        change(&mut view, |s| s.left[1] = None);
        assert_eq!(view.part("menu-item-0"), Some(row));
        change(&mut view, |s| s.left[1] = Some(185.));
        change(&mut view, |s| s.hidden[1] = true);
        assert!(root.is_open());
        if presentation == Presentation::Sheet {
            assert_eq!(view.part("tip"), None);
            change(&mut view, |s| s.hidden[0] = true);
            assert!(root.is_open() && child.is_open());
            assert_eq!(view.part("menu-item-0"), Some(row));
            continue;
        }
        assert!(!child.is_open());
        let reason = PopupResultReason::Closed(MenuOpenChangeReason::AnchorHidden);
        assert_eq!(child_result.now_or_never().unwrap().reason, reason);
        let root_result = wait(&mut view, &root, 0);
        change(&mut view, |s| s.hidden[0] = true);
        assert!(!root.is_open());
        assert_eq!(root_result.now_or_never().unwrap().reason, reason);
        assert!(!view.read(|_, w, cx| root.trigger_element(cx).unwrap().focus.is_focused(w)));
    }
}

#[gpui::test]
fn trigger_menu_follows_its_explicit_anchor_and_restarts_placement_after_dismissal(
    cx: &mut TestAppContext,
) {
    use crate::trigger_menu::{
        TriggerDefinition, TriggerMenu, TriggerMenuContent, TriggerMenuContentProps,
        TriggerMenuDataItem, TriggerMenuOpenChangeReason, TriggerMenuOptions,
    };
    let closed = Rc::new(Cell::new(None));
    let mut view = mount(cx, |window, cx| {
        let anchors = ["A", "B"].map(|key| Parts::default().ensure("anchor", &key.into(), cx));
        let menu = cx.new(|cx| {
            let mut menu = TriggerMenu::from_options(
                "People",
                cx.focus_handle(),
                TriggerMenuOptions {
                    triggers: vec![TriggerDefinition::new(
                        "@",
                        vec![TriggerMenuDataItem::new("ada", "Ada")],
                    )],
                    on_open_change: Some(Rc::new({
                        let closed = closed.clone();
                        move |open, _, details| {
                            if !open {
                                closed.set(Some(details.reason));
                            }
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .content(TriggerMenuContent::new(
                TriggerMenuContentProps {
                    anchor: Some(anchors[0].clone().into()),
                    ..Default::default()
                },
                |_| div().w(px(130.)),
            ));
            menu.update_editor("@", 1..1, Bounds::default(), cx);
            menu
        });
        Scene {
            menu,
            anchors,
            left: [Some(120.), None],
            hidden: [false; 2],
        }
    });
    view.settle();
    let row = view.part("trigger-suggestion-0").unwrap();
    change(&mut view, |s| s.left[0] = None);
    assert_eq!(view.part("trigger-suggestion-0"), Some(row));
    assert_eq!(closed.get(), None);
    change(&mut view, |s| s.left[0] = Some(220.));
    assert_eq!(
        view.part("trigger-suggestion-0"),
        Some(row + point(px(100.), px(0.)))
    );
    change(&mut view, |s| s.hidden[0] = true);
    assert_eq!(
        closed.get(),
        Some(TriggerMenuOpenChangeReason::AnchorHidden)
    );
    let menu = view.read(|s, _, _| s.menu.clone());
    menu.update(view.context(), |menu, cx| {
        assert!(!menu.is_open());
        assert!(menu.reopen(cx));
    });
    view.settle();
    assert_eq!(
        view.part("trigger-suggestion-0"),
        Some(row - point(px(120.), px(120.)))
    );
}

#[gpui::test]
fn default_content_tracks_and_retains_an_open_controllers_anchor(cx: &mut TestAppContext) {
    let root = create_menu_controller();
    let mut view = mount(cx, |window, cx| Scene {
        menu: cx.new(|cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(root.clone()),
                    items: vec![MenuItem::action("save", "Save").into()],
                    ..Default::default()
                },
                window,
                cx,
            )
        }),
        anchors: ["A", "B"].map(|key| Parts::default().ensure("anchor", &key.into(), cx)),
        left: [Some(120.), None],
        hidden: [false; 2],
    });
    follow(&mut view, &root, 0);
    let row = view.part("menu-item-0").unwrap();
    follow(&mut view, &root, 1);
    assert_eq!(view.part("menu-item-0"), Some(row));
    change(&mut view, |s| s.left[1] = Some(200.));
    assert_eq!(view.part("menu-item-0"), Some(row + point(px(80.), px(0.))));
    change(&mut view, |s| s.hidden[1] = true);
    assert!(!root.is_open());
}

#[gpui::test]
fn a_still_bound_inline_trigger_that_stops_rendering_asks_once(cx: &mut TestAppContext) {
    let root = create_menu_controller();
    let hidden = Rc::new(Cell::new(false));
    let requests = Rc::new(Cell::new(0));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(root.clone()),
                items: vec![MenuItem::action("save", "Save").into()],
                on_open_change: Some(Rc::new({
                    let requests = requests.clone();
                    move |open, details| {
                        if !open {
                            assert_eq!(details.reason, MenuOpenChangeReason::AnchorHidden);
                            requests.set(requests.get() + 1);
                            details.cancel();
                        }
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .trigger(
            MenuTrigger::new(Default::default(), {
                let hidden = hidden.clone();
                move |_| {
                    div()
                        .ml(px(120.))
                        .w(px(80.))
                        .h(px(30.))
                        .when(hidden.get(), |d| d.hidden())
                }
            }),
            window,
            cx,
        )
    });
    view.context().update(|window, _| window.activate_window());
    view.settle();
    let trigger = view.read(|_, _, cx| root.trigger_element(cx).unwrap().bounds.center());
    view.click(trigger, gpui::Modifiers::default());
    view.settle();
    let row = view.part("menu-item-0").unwrap();
    for (hide, count) in [(true, 1), (true, 1), (false, 1), (true, 2)] {
        hidden.set(hide);
        view.root()
            .clone()
            .update(view.context(), |_, cx| cx.notify());
        view.settle();
        assert_eq!(requests.get(), count);
        assert!(root.is_open());
        assert_eq!(view.part("menu-item-0"), Some(row));
    }
    hidden.set(false);
    refresh(&mut view);
    let point = point(px(300.), px(150.));
    view.context().update(|window, cx| {
        drop(root.open(
            MenuOpenOptions {
                payload: Some(Some("elsewhere".into())),
                anchor: Some(point.into()),
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    view.settle();
    let moved = view.part("menu-item-0").unwrap();
    assert_ne!(moved, row);
    hidden.set(true);
    refresh(&mut view);
    assert_eq!(requests.get(), 2);
    assert_eq!(root.anchor().unwrap().origin, point);
    assert_eq!(view.part("menu-item-0"), Some(moved));
}

struct ExternalAnchorScene {
    menu: Entity<Menu>,
    controller: MenuController,
    mounted: [bool; 2],
    late: bool,
    hide_on_switch: bool,
    hidden: [bool; 2],
}

impl Render for ExternalAnchorScene {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut scene = div().size_full().flex().gap(px(120.));
        for (i, key) in ["external-first", "external-second"]
            .into_iter()
            .enumerate()
        {
            let mut slot = div().w(px(80.)).h(px(30.)).flex_none();
            if self.mounted[i] {
                let hidden = self.hidden[i];
                slot = slot.child(
                    MenuTrigger::new(Default::default(), {
                        let hide_on_open = i == 1 && self.hide_on_switch;
                        move |state| {
                            div()
                                .size_full()
                                .when(hide_on_open && state.open, |d| d.hidden())
                        }
                    })
                    .bind(key, key, &self.controller, window, cx)
                    .when(hidden, |trigger| trigger.hidden())
                    .debug_selector(move || key.into()),
                );
            }
            scene = if self.late {
                scene.child(deferred(slot).priority(10))
            } else {
                scene.child(slot)
            };
        }
        scene.child(self.menu.clone())
    }
}

#[gpui::test]
fn only_the_selected_bound_external_trigger_reports_a_lost_layout_box(cx: &mut TestAppContext) {
    use MenuOpenChangeReason::{AnchorHidden, Imperative};

    let controller = create_menu_controller();
    let reasons = Rc::new(RefCell::new(Vec::new()));
    let during_render = Rc::new(Cell::new(None));
    let mut view = mount(cx, |window, cx| ExternalAnchorScene {
        menu: cx.new(|cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(controller.clone()),
                    items: vec![MenuItem::action("save", "Save").into()],
                    on_open_change: Some(Rc::new({
                        let reasons = reasons.clone();
                        move |open, details| {
                            if !open {
                                assert!(details.event.is_none());
                                reasons.borrow_mut().push(details.reason);
                                details.cancel();
                            }
                        }
                    })),
                    ..Default::default()
                },
                window,
                cx,
            )
            .external_triggers()
            .content(MenuContent::new(Default::default(), {
                let controller = controller.clone();
                let during_render = during_render.clone();
                move |_| {
                    during_render.set(controller.anchor());
                    div().w(px(90.))
                }
            }))
        }),
        controller: controller.clone(),
        mounted: [true; 2],
        late: false,
        hide_on_switch: false,
        hidden: [false; 2],
    });
    view.context().update(|window, _| window.activate_window());
    view.settle();
    // A fresh open before the next frame must not see the last closed frame's box.
    let root = view.root().clone();
    view.context().update(|window, cx| {
        root.update(cx, |scene, cx| {
            scene.hidden[0] = true;
            cx.notify();
        });
        drop(controller.open(Default::default(), window, cx));
    });
    view.settle();
    assert!(reasons.borrow().is_empty(), "{:?}", reasons.borrow());
    assert_eq!(controller.anchor(), None);
    assert_eq!(
        view.read(|_, _, cx| controller.popup_element(cx).unwrap().bounds.origin),
        point(px(0.), px(4.))
    );
    root.update(view.context(), |scene, cx| {
        scene.hidden[0] = false;
        cx.notify();
    });
    view.settle();
    let first = view.part("external-first").unwrap();
    let second = view.part("external-second").unwrap();
    assert!(controller.anchor().unwrap().contains(&first));
    let first_row = view.part("menu-item-0").unwrap();
    root.update(view.context(), |scene, cx| {
        scene.late = true;
        cx.notify();
    });
    view.settle();
    assert!(reasons.borrow().is_empty(), "{:?}", reasons.borrow());
    assert_eq!(during_render.get(), controller.anchor());
    root.update(view.context(), |scene, cx| {
        scene.late = false;
        cx.notify();
    });
    view.settle();

    for (hidden, expected) in [
        ([false, true], 0),
        ([true, true], 1),
        ([true, true], 1),
        ([false, false], 1),
        ([true, false], 2),
    ] {
        root.update(view.context(), |scene, cx| {
            scene.hidden = hidden;
            cx.notify();
        });
        view.settle();
        assert_eq!(*reasons.borrow(), vec![AnchorHidden; expected]);
        assert_eq!(controller.anchor().is_none(), hidden[0]);
        assert!(view.read(|_, _, cx| controller.trigger_element(cx).is_some()));
        assert!(controller.is_open());
        assert_eq!(view.part("menu-item-0"), Some(first_row));
    }

    root.update(view.context(), |scene, cx| {
        scene.hide_on_switch = true;
        cx.notify();
    });
    view.settle();
    view.click(second, gpui::Modifiers::default());
    view.settle();
    assert_eq!(controller.anchor(), None);
    assert_eq!(*reasons.borrow(), [AnchorHidden, AnchorHidden]);
    assert_eq!(view.part("menu-item-0"), Some(first_row));
    root.update(view.context(), |scene, cx| {
        scene.hide_on_switch = false;
        cx.notify();
    });
    view.settle();
    assert!(controller.anchor().unwrap().contains(&second));
    let second_row = view.part("menu-item-0").unwrap();
    assert_ne!(first_row, second_row);
    assert_eq!(*reasons.borrow(), [AnchorHidden, AnchorHidden]);

    root.update(view.context(), |scene, cx| {
        scene.mounted[1] = false;
        cx.notify();
    });
    view.settle();
    assert_eq!(*reasons.borrow(), [AnchorHidden, AnchorHidden, Imperative]);
    assert!(controller.is_open());
    assert_eq!(view.part("menu-item-0"), Some(second_row));

    // A fresh binding with the same key has never rendered a box.
    for (hidden, expected) in [(true, 3), (false, 3), (true, 4)] {
        root.update(view.context(), |scene, cx| {
            scene.mounted[1] = true;
            scene.hidden[1] = hidden;
            cx.notify();
        });
        view.settle();
        assert_eq!(reasons.borrow().len(), expected);
        assert_eq!(controller.anchor().is_none(), hidden);
        assert_eq!(view.part("menu-item-0"), Some(second_row));
    }
    assert_eq!(reasons.borrow().last(), Some(&AnchorHidden));
}

fn refresh(view: &mut Mounted<Menu>) {
    view.root()
        .clone()
        .update(view.context(), |_, cx| cx.notify());
    view.settle();
}

#[gpui::test]
fn controlled_menu_tracks_an_empty_box_and_restarts_hidden_after_owner_close(
    cx: &mut TestAppContext,
) {
    let root = create_menu_controller();
    let hidden = Rc::new(Cell::new(true));
    let requests = Rc::new(Cell::new(0));
    let mut view = mount(cx, |window, cx| {
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(root.clone()),
                open: Some(true),
                items: vec![MenuItem::action("save", "Save").into()],
                on_open_change: Some(Rc::new({
                    let requests = requests.clone();
                    move |open, details| {
                        assert!(!open);
                        assert_eq!(details.reason, MenuOpenChangeReason::AnchorHidden);
                        requests.set(requests.get() + 1);
                    }
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .trigger(
            MenuTrigger::new(Default::default(), {
                let hidden = hidden.clone();
                move |_| {
                    div()
                        .ml(px(120.))
                        .size_0()
                        .when(hidden.get(), |d| d.hidden())
                }
            }),
            window,
            cx,
        )
        .content(
            MenuContent::new(Default::default(), |_| div().w(px(90.))).arrow(MenuArrow::new(
                |_| {
                    div()
                        .size(px(8.))
                        .debug_selector(|| "tip".into())
                        .into_any_element()
                },
            )),
        )
    });
    view.settle();
    let placement =
        |view: &mut Mounted<Menu>| [view.part("menu-item-0").unwrap(), view.part("tip").unwrap()];
    let initial = placement(&mut view);
    assert_eq!(root.anchor(), None);
    hidden.set(false);
    refresh(&mut view);
    let visible = placement(&mut view);
    assert_eq!(visible, initial.map(|p| p + point(px(120.), px(0.))));
    assert_eq!(root.anchor().unwrap().size, gpui::Size::default());
    let menu = view.root().clone();
    menu.update(view.context(), |menu, cx| {
        menu.set_trigger_disabled(true, cx)
    });
    view.settle();
    assert_eq!(requests.get(), 0);
    hidden.set(true);
    for _ in 0..2 {
        refresh(&mut view);
        assert_eq!(requests.get(), 1);
        assert_eq!(root.anchor(), None);
        assert_eq!(placement(&mut view), visible);
    }
    menu.update(view.context(), |menu, cx| {
        menu.set_controlled_open(false, cx);
        menu.set_controlled_open(true, cx);
    });
    view.settle();
    assert_eq!(requests.get(), 1);
    assert_eq!(placement(&mut view), initial);
}

#[gpui::test]
fn context_loss_follows_the_keyboard_area_but_not_the_pointer(cx: &mut TestAppContext) {
    use crate::menu::MenuContextTrigger;
    let root = create_menu_controller();
    let hidden = Rc::new(Cell::new(false));
    let mut view = mount(cx, |window, cx| {
        Menu::new(
            "Edit",
            vec![MenuItem::action("copy", "Copy").into()],
            window,
            cx,
        )
        .controller(root.clone(), cx)
        .context_trigger(MenuContextTrigger::new(Default::default(), {
            let hidden = hidden.clone();
            move |_| {
                div()
                    .w(px(190.))
                    .h(px(44.))
                    .when(hidden.get(), |area| area.hidden())
            }
        }))
    });
    view.context().update(|window, _| window.activate_window());
    view.settle();
    let trigger = view.read(|_, _, cx| root.trigger_element(cx).unwrap());
    let at = trigger.bounds.center();
    view.context()
        .simulate_mouse_down(at, MouseButton::Right, gpui::Modifiers::none());
    view.context()
        .simulate_mouse_up(at, MouseButton::Right, gpui::Modifiers::none());
    view.settle();
    let row = view.part("menu-item-0").unwrap();
    hidden.set(true);
    refresh(&mut view);
    assert_eq!(root.anchor().unwrap().origin, at);
    assert_eq!(view.part("menu-item-0"), Some(row));
    assert!(view.context().update(|_, cx| root.hide(cx)));
    hidden.set(false);
    refresh(&mut view);
    view.context().update(|w, cx| trigger.focus.focus(w, cx));
    view.context().simulate_keystrokes("shift-f10");
    view.settle();
    assert!(root.is_open());
    assert_eq!(root.anchor(), Some(trigger.bounds));
    hidden.set(true);
    refresh(&mut view);
    assert!(!root.is_open());
    assert!(!view.read(|_, w, _| trigger.focus.is_focused(w)));
}

#[gpui::test]
fn a_hidden_opener_closes_only_the_submenu_and_sheets_ignore_both_triggers(
    cx: &mut TestAppContext,
) {
    use futures_util::FutureExt;
    for presentation in [Presentation::Popover, Presentation::Sheet] {
        let root = create_menu_controller();
        let hide_row = Rc::new(Cell::new(false));
        let hide_button = Rc::new(Cell::new(false));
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
                        .into(),
                    ],
                    presentation,
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(MenuParts {
                trigger: Rc::new({
                    let hidden = hide_button.clone();
                    move |_| {
                        div()
                            .w(px(80.))
                            .h(px(30.))
                            .when(hidden.get(), |d| d.hidden())
                    }
                }),
                item: Rc::new({
                    let hidden = hide_row.clone();
                    move |s| {
                        div()
                            .w(px(90.))
                            .h(px(24.))
                            .when(hidden.get() && s.item.value == "more", |d| d.hidden())
                    }
                }),
                ..Default::default()
            })
        });
        view.context().update(|window, cx| {
            window.activate_window();
            drop(root.open(Default::default(), window, cx));
        });
        view.settle();
        let child = view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap());
        let wait = view
            .context()
            .update(|window, cx| child.open(Default::default(), window, cx));
        view.settle();
        assert!(view.part("menu-item-0").is_some());
        hide_row.set(true);
        refresh(&mut view);
        assert!(root.is_open());
        assert_eq!(child.anchor(), None);
        if presentation == Presentation::Sheet {
            hide_button.set(true);
            refresh(&mut view);
            assert!(child.is_open() && root.is_open());
            assert!(view.part("menu-item-0").is_some());
        } else {
            assert!(!child.is_open());
            assert_eq!(
                wait.now_or_never().unwrap().reason,
                PopupResultReason::Closed(MenuOpenChangeReason::AnchorHidden)
            );
            assert!(view.part("menu-item-0").is_none());
        }
    }
}

#[gpui::test]
fn a_held_popover_follows_its_trigger_until_parent_exit_finishes(cx: &mut TestAppContext) {
    use MenuOpenChangeReason::{AnchorHidden, ParentClose};
    for (keep, reverse, finish_hidden) in [
        (false, false, false),
        (true, false, false),
        (true, false, true),
        (false, true, false),
    ] {
        let root = create_menu_controller();
        let hide = Rc::new(Cell::new(false));
        let requests = Rc::new(RefCell::new(Vec::new()));
        let item = MenuItem::submenu(
            "more",
            "More",
            vec![MenuItem::action("save", "Save").into()],
        )
        .on_submenu_open_change({
            let requests = requests.clone();
            move |open, d| {
                assert!(!open);
                assert_eq!(d.source, crate::kernel::ChangeSource::Programmatic);
                assert!(d.event.is_none());
                requests.borrow_mut().push(d.reason);
            }
        });
        let mut view = mount(cx, |window, cx| {
            Menu::from_options(
                "File",
                MenuOptions {
                    controller: Some(root.clone()),
                    open: Some(true),
                    items: vec![item.into()],
                    presentation: Presentation::Popover,
                    exit_duration: Duration::from_millis(500),
                    ..Default::default()
                },
                window,
                cx,
            )
            .parts(MenuParts {
                item: Rc::new({
                    let hide = hide.clone();
                    move |state| {
                        div()
                            .h(px(26.))
                            .when(hide.get() && state.item.value == "more", |row| row.hidden())
                    }
                }),
                ..Default::default()
            })
            .content(MenuContent::new(
                crate::menu::MenuContentProps {
                    keep_mounted: keep,
                    ..Default::default()
                },
                |_| div().w(px(120.)),
            ))
        });
        let menu = view.root().clone();
        let path = &["File", "more"];
        menu.update(view.context(), |menu, cx| {
            assert!(menu.set_controlled_submenu_open(path, true, cx));
        });
        view.settle();
        let child = view.read(|_, _, cx| root.submenu(path, cx).unwrap());
        let bounds = view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds);
        menu.update(view.context(), |menu, cx| {
            menu.set_controlled_open(false, cx)
        });
        view.settle();
        assert_eq!(requests.take(), [ParentClose]);
        for _ in 0..2 {
            hide.set(true);
            refresh(&mut view);
            assert_eq!(requests.take(), [AnchorHidden]);
            assert!(child.anchor().is_none());
            assert_eq!(
                view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds),
                bounds
            );
            refresh(&mut view);
            assert!(requests.take().is_empty());
            hide.set(false);
            refresh(&mut view);
            assert!(child.anchor().is_some());
            assert!(requests.take().is_empty());
        }
        if finish_hidden {
            hide.set(true);
            refresh(&mut view);
            assert_eq!(requests.take(), [AnchorHidden]);
        }
        if reverse {
            menu.update(view.context(), |menu, cx| {
                menu.set_controlled_open(true, cx)
            });
        }
        view.context()
            .executor()
            .advance_clock(Duration::from_millis(550));
        view.settle();
        if reverse || finish_hidden {
            assert!(requests.take().is_empty());
        } else {
            assert_eq!(requests.take(), [AnchorHidden]);
        }
        assert_eq!(child.is_open(), keep || reverse);
        assert_eq!(
            view.read(|_, _, cx| child.popup_element(cx).is_some()),
            reverse
        );
        hide.set(false);
        menu.update(view.context(), |menu, cx| {
            menu.set_controlled_open(true, cx)
        });
        view.settle();
        assert!(child.is_open());
        assert_eq!(
            view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds),
            bounds
        );
        assert!(requests.take().is_empty());
    }
}

#[gpui::test]
fn an_exiting_root_keeps_placing_a_late_virtual_popup_and_its_arrow(cx: &mut TestAppContext) {
    use crate::platform::{PhysicalSide, VirtualAnchor};
    let (mut view, root) = scene(
        cx,
        MenuOptions {
            exit_duration: Duration::from_millis(500),
            ..Default::default()
        },
    );
    follow(&mut view, &root, 0);
    let child = view.read(|_, _, cx| root.submenu(&["File", "more"], cx).unwrap());
    assert!(view.context().update(|_, cx| root.hide(cx)));
    view.settle();
    let point_at = Rc::new(Cell::new(point(px(240.), px(120.))));
    let anchor = VirtualAnchor::Rect(Rc::new({
        let point_at = point_at.clone();
        move || Bounds::new(point_at.get(), Default::default())
    }));
    view.context().update(|window, cx| {
        drop(child.open(
            MenuOpenOptions {
                anchor: Some(anchor.into()),
                ..Default::default()
            },
            window,
            cx,
        ));
    });
    view.settle();
    let width = view.read(|_, w, _| w.viewport_size().width);
    for (x, side) in [
        (px(240.), PhysicalSide::Right),
        (width - px(20.), PhysicalSide::Left),
    ] {
        point_at.set(point(x, px(120.)));
        change(&mut view, |_| {});
        let popup = view.read(|_, _, cx| child.popup_element(cx).unwrap().bounds);
        assert_eq!(view.context().debug_bounds("menu-exit-1"), Some(popup));
        let edge = if side == PhysicalSide::Right {
            popup.left()
        } else {
            popup.right()
        };
        assert_eq!(edge, x);
        let tip = view.read(|scene, _, cx| {
            let menu = scene.menu.read(cx);
            menu.state.arrows.borrow()[&Child(1)]
        });
        assert_eq!(tip.0, side);
        assert_eq!(tip.1.center().x, edge);
        view.read(|_, _, cx| assert!(child.tree_contains(tip.1.center(), cx)));
    }
    assert!(view.context().update(|_, cx| child.hide(cx)));
    view.settle();
    assert!(!child.is_mounted());
    assert!(view.part("menu-exit-1").is_none());
    assert!(root.is_mounted());
}

#[gpui::test]
fn accepting_anchor_loss_removes_a_held_panel_during_exit(cx: &mut TestAppContext) {
    use futures_util::FutureExt;
    let (mut view, root) = scene(
        cx,
        MenuOptions {
            exit_duration: Duration::from_millis(500),
            open: Some(true),
            ..Default::default()
        },
    );
    let (menu, child) =
        view.read(|s, _, cx| (s.menu.clone(), root.submenu(&["File", "more"], cx).unwrap()));
    menu.update(view.context(), |menu, cx| {
        menu.set_controlled_open(false, cx)
    });
    view.settle();
    change(&mut view, |s| s.hidden[1] = false);
    let anchor = view.read(|s, _, _| s.anchors[1].clone());
    let result = view.context().update(|w, cx| {
        child.open(
            MenuOpenOptions {
                anchor: Some(anchor.into()),
                ..Default::default()
            },
            w,
            cx,
        )
    });
    view.settle();
    let at = view.part("menu-exit-1").unwrap();
    view.read(|_, _, cx| assert!(root.tree_contains(at, cx)));
    change(&mut view, |s| s.hidden[1] = true);
    assert_eq!(
        result.now_or_never().unwrap().reason,
        PopupResultReason::Closed(MenuOpenChangeReason::AnchorHidden)
    );
    assert!(root.is_mounted() && !child.is_mounted());
    view.read(|_, _, cx| {
        assert!(child.popup_element(cx).is_none());
        assert!(!root.tree_contains(at, cx));
    });
    assert!(view.part("menu-exit-1").is_none());
}
