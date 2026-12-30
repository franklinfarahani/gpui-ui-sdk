// Upstream tests the stack through popups and `create-popup.test.ts` (layer 6).
// These cover `bindLayer`'s own promises.
use super::*;
use gpui::{
    Context, FocusHandle, InteractiveElement, KeyDownEvent, Modifiers, MouseButton, ParentElement,
    Render, Styled, TestAppContext, div, point, px, size,
};

type Heard = Rc<RefCell<Vec<(&'static str, LayerDismissReason)>>>;

#[derive(Default)]
struct Page {
    inner: bool,
    modal: bool,
    blur: bool,
    top: bool,
    toast: bool,
    heard: Heard,
    // Presses that reached the page beneath the layers.
    beneath: Rc<Cell<usize>>,
}

#[track_caller]
fn layer(name: &'static str, heard: &Heard, at: f32, options: &Page) -> AnyElement {
    let heard = heard.clone();
    bind_layer(
        div()
            .absolute()
            .top(px(at))
            .left(px(at))
            .w(px(100.))
            .h(px(100.)),
        BindLayerOptions {
            modal: options.modal,
            close_on_blur: options.blur,
            top_layer: options.top,
            ..BindLayerOptions::new(move |reason, _, _, _| heard.borrow_mut().push((name, reason)))
        },
    )
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let beneath = self.beneath.clone();
        div()
            .size_full()
            .child(
                div()
                    .absolute()
                    .size_full()
                    .on_mouse_down(MouseButton::Left, move |_, _, _| {
                        beneath.set(beneath.get() + 1);
                    }),
            )
            .child(layer("outer", &self.heard, 0., self))
            .children(
                self.inner
                    .then(|| layer("inner", &self.heard, 150., &Page::default())),
            )
            .children(self.toast.then(|| {
                bind_persistent_layer(
                    div()
                        .absolute()
                        .top(px(0.))
                        .left(px(300.))
                        .w(px(100.))
                        .h(px(50.)),
                )
            }))
    }
}

fn page_with(
    cx: &mut TestAppContext,
    page: Page,
) -> (Heard, Rc<Cell<usize>>, &mut gpui::VisualTestContext) {
    let heard = page.heard.clone();
    let beneath = page.beneath.clone();
    let (_, cx) = cx.add_window_view(move |_, _| page);
    cx.simulate_resize(size(px(400.), px(400.)));
    cx.run_until_parked();
    (heard, beneath, cx)
}

fn page(cx: &mut TestAppContext, inner: bool) -> (Heard, &mut gpui::VisualTestContext) {
    let (heard, _, cx) = page_with(
        cx,
        Page {
            inner,
            blur: true,
            ..Page::default()
        },
    );
    (heard, cx)
}

fn press(cx: &mut gpui::VisualTestContext, x: f32, y: f32) {
    cx.simulate_mouse_down(point(px(x), px(y)), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn escape_goes_to_the_topmost_layer(cx: &mut TestAppContext) {
    let (heard, cx) = page(cx, true);
    cx.simulate_keystrokes("escape");
    assert_eq!(*heard.borrow(), [("inner", LayerDismissReason::EscapeKey)]);
}

#[gpui::test]
fn bind_layer_reports_the_dismissal_input(cx: &mut TestAppContext) {
    type Dismissal = (LayerDismissReason, Option<InputEvent>);
    struct InputLayer(Rc<RefCell<Vec<Dismissal>>>);

    impl Render for InputLayer {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let heard = self.0.clone();
            let options = BindLayerOptions {
                close_on_blur: true,
                ..BindLayerOptions::new(move |reason, event, _, _| {
                    heard.borrow_mut().push((reason, event));
                })
            };
            div()
                .size_full()
                .child(bind_layer(div().size(px(100.)), options))
        }
    }

    let heard = Rc::new(RefCell::new(Vec::new()));
    let (_, cx) = cx.add_window_view(|_, _| InputLayer(heard.clone()));
    cx.simulate_resize(size(px(400.), px(400.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    cx.simulate_keystrokes("escape");
    cx.simulate_mouse_down(
        point(px(200.), px(250.)),
        MouseButton::Left,
        Modifiers {
            shift: true,
            ..Modifiers::none()
        },
    );
    cx.deactivate_window();
    cx.run_until_parked();
    assert!(matches!(
        heard.borrow().as_slice(),
        [
            (LayerDismissReason::EscapeKey, Some(InputEvent::Key(key))),
            (LayerDismissReason::OutsidePress, Some(InputEvent::MouseDown(press))),
            (LayerDismissReason::WindowBlur, None),
        ] if key.keystroke.key == "escape"
            && press.position == point(px(200.), px(250.))
            && press.button == MouseButton::Left
            && press.modifiers.shift
    ));
}

#[gpui::test]
fn a_press_inside_a_layer_above_closes_nothing_below(cx: &mut TestAppContext) {
    let (heard, cx) = page(cx, true);
    press(cx, 200., 200.);
    assert!(heard.borrow().is_empty());
}

#[gpui::test]
fn a_press_inside_a_layer_closes_only_those_above_it(cx: &mut TestAppContext) {
    let (heard, cx) = page(cx, true);
    press(cx, 50., 50.);
    assert_eq!(
        *heard.borrow(),
        [("inner", LayerDismissReason::OutsidePress)]
    );
}

#[gpui::test]
fn a_press_outside_every_layer_closes_them_all(cx: &mut TestAppContext) {
    let (heard, cx) = page(cx, true);
    press(cx, 350., 350.);
    assert_eq!(
        *heard.borrow(),
        [
            ("inner", LayerDismissReason::OutsidePress),
            ("outer", LayerDismissReason::OutsidePress),
        ]
    );
}

#[gpui::test]
fn the_window_losing_focus_closes_a_layer_that_asks(cx: &mut TestAppContext) {
    let (heard, cx) = page(cx, false);
    cx.run_until_parked();
    assert!(heard.borrow().is_empty());
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(cx.update(|window, _| window.is_window_active()));
    cx.deactivate_window();
    cx.run_until_parked();
    assert_eq!(*heard.borrow(), [("outer", LayerDismissReason::WindowBlur)]);
}

#[gpui::test]
fn escape_in_another_window_leaves_the_layer_and_reaches_that_window(cx: &mut TestAppContext) {
    struct Other(FocusHandle, Rc<Cell<usize>>);
    impl Render for Other {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let heard = self.1.clone();
            div()
                .size_full()
                .track_focus(&self.0)
                .on_key_down(move |event: &KeyDownEvent, _, _| {
                    if event.keystroke.key == "escape" {
                        heard.set(heard.get() + 1);
                    }
                })
        }
    }
    let (heard, _) = page(cx, false);
    let escapes = Rc::new(Cell::new(0));
    let seen = escapes.clone();
    let (_, other) = cx.add_window_view(move |window, cx| {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Other(focus, seen)
    });
    other.run_until_parked();
    other.simulate_keystrokes("escape");
    assert!(heard.borrow().is_empty());
    assert_eq!(escapes.get(), 1);
}

#[gpui::test]
fn a_press_inside_a_persistent_layer_closes_nothing(cx: &mut TestAppContext) {
    let (heard, _, cx) = page_with(
        cx,
        Page {
            toast: true,
            ..Page::default()
        },
    );
    press(cx, 350., 20.);
    assert!(heard.borrow().is_empty());
    press(cx, 350., 350.);
    assert_eq!(
        *heard.borrow(),
        [("outer", LayerDismissReason::OutsidePress)]
    );
}

#[gpui::test]
fn a_persistent_layer_stays_above_a_later_top_layer(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct PersistentPage {
        popup: bool,
        pressed: Rc<Cell<usize>>,
        dismissed: Rc<RefCell<Vec<LayerDismissReason>>>,
    }

    impl Render for PersistentPage {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let pressed = self.pressed.clone();
            let dismissed = self.dismissed.clone();
            div()
                .size_full()
                .child(bind_persistent_layer(
                    div()
                        .absolute()
                        .top(px(25.))
                        .left(px(25.))
                        .size(px(100.))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, move |_, _, _| {
                            pressed.set(pressed.get() + 1);
                        }),
                ))
                .children(self.popup.then(|| {
                    bind_layer(
                        div().absolute().size(px(150.)),
                        BindLayerOptions {
                            modal: true,
                            top_layer: true,
                            ..BindLayerOptions::new(move |reason, _, _, _| {
                                dismissed.borrow_mut().push(reason);
                            })
                        },
                    )
                }))
        }
    }

    let (view, cx) = cx.add_window_view(|_, _| PersistentPage::default());
    cx.simulate_resize(size(px(400.), px(400.)));
    cx.run_until_parked();
    let (pressed, dismissed) = view.update(cx, |view, cx| {
        view.popup = true;
        cx.notify();
        (view.pressed.clone(), view.dismissed.clone())
    });
    cx.run_until_parked();

    press(cx, 50., 50.);
    assert_eq!(pressed.get(), 1);
    assert!(dismissed.borrow().is_empty());
    cx.simulate_keystrokes("escape");
    assert_eq!(*dismissed.borrow(), [LayerDismissReason::EscapeKey]);
}

#[gpui::test]
fn a_press_outside_a_layer_reaches_the_page(cx: &mut TestAppContext) {
    let (heard, beneath, cx) = page_with(cx, Page::default());
    press(cx, 350., 350.);
    assert_eq!(
        *heard.borrow(),
        [("outer", LayerDismissReason::OutsidePress)]
    );
    assert_eq!(beneath.get(), 1);
}

#[gpui::test]
fn a_press_outside_a_modal_layer_closes_it_without_reaching_the_page(cx: &mut TestAppContext) {
    let (heard, beneath, cx) = page_with(
        cx,
        Page {
            modal: true,
            ..Page::default()
        },
    );
    press(cx, 350., 350.);
    assert_eq!(
        *heard.borrow(),
        [("outer", LayerDismissReason::OutsidePress)]
    );
    assert_eq!(beneath.get(), 0);
}

#[gpui::test]
fn a_top_layer_closes_on_a_press_outside_and_not_inside(cx: &mut TestAppContext) {
    let (heard, _, cx) = page_with(
        cx,
        Page {
            top: true,
            ..Page::default()
        },
    );
    press(cx, 50., 50.);
    assert!(heard.borrow().is_empty());
    press(cx, 350., 350.);
    assert_eq!(
        *heard.borrow(),
        [("outer", LayerDismissReason::OutsidePress)]
    );
}

#[gpui::test]
fn an_outside_press_listener_leaves_escape_with_the_native_layer(cx: &mut TestAppContext) {
    struct Host(NativeLayer);
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            bind_popup_input(
                "test-input",
                None,
                None,
                None,
                |_, _| false,
                |_, _, _, _| panic!("unexpected outside press"),
            )
        }
    }
    let (host, cx) = cx.add_window_view(|window, cx| {
        let panel = cx.focus_handle();
        Host(NativeLayer::push(window, cx, &panel, None, |_, _| false))
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| host.update(cx, |host, cx| assert!(host.0.topmost(window, cx))));
}

#[gpui::test]
fn a_closed_target_is_window_local_and_a_targetless_close_replaces_it(cx: &mut TestAppContext) {
    let first = cx.add_window(|_, _| Page::default());
    let second = cx.add_window(|_, _| Page::default());
    first.update(cx, |_, window, cx| {
        let target = cx.focus_handle();
        let id = window.window_handle().window_id();
        mark_layer_closed(id, ClosedLayer::Target(Some(target.downgrade())), cx);
        second.update(cx, |_, other, cx| {
            assert!(recently_closed(other, cx).is_none());
        }).unwrap();
        assert!(matches!(recently_closed(window, cx), Some(ClosedLayer::Target(Some(handle))) if handle.upgrade() == Some(target)));
        mark_layer_closed(id, ClosedLayer::Target(None), cx);
        assert!(matches!(recently_closed(window, cx), Some(ClosedLayer::Target(None))));
    }).unwrap();
    cx.run_until_parked();
    first
        .update(cx, |_, window, cx| {
            assert!(recently_closed(window, cx).is_none())
        })
        .unwrap();
}

#[gpui::test]
fn the_virtual_focus_trigger_belongs_to_its_active_native_layer(cx: &mut TestAppContext) {
    struct Host {
        _layer: NativeLayer,
        trigger: FocusHandle,
        field: FocusHandle,
    }
    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .track_focus(&self.trigger)
                .child(div().track_focus(&self.field))
        }
    }
    let (host, cx) = cx.add_window_view(|window, cx| {
        let trigger = cx.focus_handle();
        let panel = cx.focus_handle();
        Host {
            _layer: NativeLayer::push(window, cx, &panel, Some(trigger.clone()), |_, _| false),
            trigger,
            field: cx.focus_handle(),
        }
    });
    crate::testing::settle(cx);
    cx.update(|window, cx| {
        let host = host.read(cx);
        for focus in [&host.trigger, &host.field] {
            assert!(matches!(
                opener_layer(focus, window, cx),
                Some(OpenerLayer::Other)
            ));
        }
    });
}
