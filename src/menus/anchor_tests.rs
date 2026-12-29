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
