use super::*;
use crate::menu::{
    MenuArrow, MenuContent, MenuContentProps, MenuOpenOptions, MenuOptions, MenuViewport,
    create_menu_controller,
};
use crate::popups::Presentation;
use crate::testing::{settle, tap};
use gpui::{Modifiers, TestAppContext, size};

#[gpui::test]
fn sheet_viewport_stays_at_the_root_as_nested_content_follows_the_payload(cx: &mut TestAppContext) {
    let controller = create_menu_controller();
    let content = Rc::new(RefCell::new(Vec::new()));
    let viewport = Rc::new(RefCell::new(Vec::new()));
    let payloads = Rc::new(RefCell::new(Vec::new()));
    let changes = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|window, cx| {
        let more = MenuItem::submenu(
            "more",
            "More",
            vec![
                MenuItem::submenu(
                    "move",
                    "Move",
                    vec![MenuItem::action("save", "Save").into()],
                )
                .into(),
            ],
        )
        .on_submenu_open_change({
            let changes = changes.clone();
            move |open, _| changes.borrow_mut().push(open)
        });
        Menu::from_options(
            "File",
            MenuOptions {
                controller: Some(controller.clone()),
                items: vec![more.into()],
                presentation: Presentation::Sheet,
                exit_duration: Duration::from_millis(200),
                on_payload_change: Some(Rc::new({
                    let payloads = payloads.clone();
                    move |payload, _| payloads.borrow_mut().push(payload.cloned())
                })),
                ..Default::default()
            },
            window,
            cx,
        )
        .parts(MenuParts {
            content: Rc::new({
                let content = content.clone();
                move |state| {
                    content.borrow_mut().push(state);
                    div().h(px(100.))
                }
            }),
            ..Default::default()
        })
        .viewport(MenuViewport::new({
            let viewport = viewport.clone();
            move |state| {
                viewport.borrow_mut().push(state);
                div().debug_selector(|| "sheet-root".into()).child(
                    div()
                        .absolute()
                        .size_full()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, _| {
                            panic!("exiting sheet caught a press")
                        }),
                )
            }
        }))
    });
    let size = size(px(560.), px(500.));
    cx.simulate_resize(size);
    settle(cx);
    assert!(content.borrow().is_empty());
    assert!(viewport.borrow().is_empty());
    let show = |cx: &mut gpui::VisualTestContext, value: &'static str| {
        cx.update(|window, cx| {
            drop(controller.open(
                MenuOpenOptions {
                    payload: Some(Some(value.into())),
                    ..Default::default()
                },
                window,
                cx,
            ))
        });
    };
    let check = |cx: &mut gpui::VisualTestContext, depth, open, value: &'static str| {
        settle(cx);
        // Inspect one render after the key dispatch and its focus updates.
        content.take();
        viewport.take();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let [panel]: [_; 1] = content.take().try_into().unwrap();
        let [root]: [_; 1] = viewport.take().try_into().unwrap();
        assert_eq!((panel.depth, panel.nested), (depth, depth > 0));
        assert_eq!((root.depth, root.nested), (0, false));
        for state in [root, panel] {
            assert_eq!(state.open, open);
            assert_eq!(state.presentation, Presentation::Sheet);
            assert_eq!(state.payload, Some(value.into()));
        }
        if open {
            assert_eq!(
                cx.debug_bounds("sheet-root"),
                Some(Bounds::new(Point::default(), size))
            );
            cx.update(|_, cx| {
                let path = &["File", "more", "move"][..=depth];
                let current = if depth == 0 {
                    controller.clone()
                } else {
                    controller.submenu(path, cx).unwrap()
                };
                let bounds = current.popup_element(cx).unwrap().bounds;
                assert_eq!(bounds.bottom(), size.height);
                assert_eq!(bounds.size.height, px(100.));
                assert!(!controller.tree_contains(point(px(20.), px(25.)), cx));
            });
        }
    };
    show(cx, "Ada");
    check(cx, 0, true, "Ada");
    for (key, depth) in [
        ("right", 1),
        ("right", 2),
        ("escape", 1),
        ("left", 0),
        ("right", 1),
    ] {
        cx.simulate_keystrokes(key);
        check(cx, depth, true, "Ada");
    }
    assert_eq!(*changes.borrow(), [true, false, true]);
    assert_eq!(*payloads.borrow(), [Some("Ada".into())]);
    show(cx, "Grace");
    check(cx, 1, true, "Grace");
    assert_eq!(
        *payloads.borrow(),
        [Some("Ada".into()), Some("Grace".into())]
    );
    cx.update(|_, cx| assert!(controller.hide(cx)));
    check(cx, 0, false, "Grace");
    assert!(cx.debug_bounds("menu-exit-1").is_none());
    assert_eq!(
        cx.debug_bounds("menu-exit-0").unwrap().origin,
        point(px(0.), px(400.))
    );
    cx.simulate_click(point(px(230.), px(350.)), Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(200));
    settle(cx);
    assert!(cx.debug_bounds("menu-exit-0").is_none());
    viewport.take();
    content.take();
    settle(cx);
    assert!(viewport.borrow().is_empty() && content.borrow().is_empty());
}

#[gpui::test]
fn menu_arrow_and_viewport_follow_the_resolved_presentation(cx: &mut TestAppContext) {
    for presentation in [
        Presentation::Popover,
        Presentation::Sheet,
        Presentation::Auto,
    ] {
        let controller = create_menu_controller();
        let (_, cx) = cx.add_window_view(|window, cx| {
            Menu::from_options(
                "Open",
                MenuOptions {
                    default_open: true,
                    presentation,
                    controller: Some(controller.clone()),
                    items: vec![MenuItem::action("save", "Save").into()],
                    ..Default::default()
                },
                window,
                cx,
            )
            .content(
                MenuContent::new(Default::default(), |_| div().h(px(80.))).arrow(MenuArrow::new(
                    |state| {
                        assert!(state.open);
                        div()
                            .size(px(8.))
                            .debug_selector(|| "arrow".into())
                            .into_any_element()
                    },
                )),
            )
            .viewport(MenuViewport::new(|state| {
                assert_eq!(state.presentation, Presentation::Sheet);
                div().debug_selector(|| "viewport".into())
            }))
        });
        cx.simulate_resize(size(px(560.), px(500.)));
        let check = |cx: &mut gpui::VisualTestContext, sheet: bool| {
            settle(cx);
            assert!(cx.debug_bounds("menu-item-0").is_some());
            assert_eq!(cx.debug_bounds("viewport").is_some(), sheet);
            assert_eq!(cx.debug_bounds("arrow").is_some(), !sheet);
        };
        check(cx, presentation == Presentation::Sheet);
        cx.update(|_, cx| assert!(controller.hide(cx)));
        settle(cx);
        tap(cx, point(px(460.), px(160.)));
        cx.update(|window, cx| drop(controller.open(Default::default(), window, cx)));
        check(cx, presentation != Presentation::Popover);
        cx.simulate_resize(size(px(800.), px(500.)));
        check(cx, presentation != Presentation::Popover);
        cx.simulate_click(point(px(300.), px(200.)), Modifiers::none());
        settle(cx);
        assert!(!controller.is_open());
        cx.update(|window, cx| drop(controller.open(Default::default(), window, cx)));
        check(cx, presentation == Presentation::Sheet);
    }
}

#[gpui::test]
fn closed_kept_sheet_uses_a_hidden_root_viewport(cx: &mut TestAppContext) {
    let seen = Rc::new(Cell::new(None));
    let painted = Rc::new(Cell::new(false));
    let (menu, cx) = cx.add_window_view(|window, cx| {
        Menu::from_options(
            "Open",
            MenuOptions {
                presentation: Presentation::Sheet,
                items: vec![MenuItem::action("copy", "Copy").into()],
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
            |_| div(),
        ))
        .viewport(MenuViewport::new({
            let seen = seen.clone();
            let painted = painted.clone();
            move |state| {
                seen.set(Some(state.open));
                let painted = painted.clone();
                div().child(
                    gpui::canvas(|_, _, _| (), move |_, _, _, _| painted.set(true))
                        .absolute()
                        .size_0(),
                )
            }
        }))
    });
    settle(cx);
    assert_eq!(seen.take(), Some(false));
    assert!(!painted.take());
    cx.focus(&menu);
    cx.simulate_keystrokes("down");
    settle(cx);
    assert_eq!(seen.take(), Some(true));
    assert!(painted.take());
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert_eq!(seen.take(), Some(false));
    assert!(!painted.take());
}
