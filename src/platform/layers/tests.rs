// Upstream tests the stack through popups and `create-popup.test.ts` (layer 6).
// These cover `bindLayer`'s own promises.
use super::*;
use gpui::{
    Context, Modifiers, MouseButton, ParentElement, Render, Styled, TestAppContext, div, point, px,
    size,
};

type Heard = Rc<RefCell<Vec<(&'static str, LayerDismissReason)>>>;

struct Page {
    inner: bool,
    modal: bool,
    blur: bool,
    heard: Heard,
}

#[track_caller]
fn layer(name: &'static str, heard: &Heard, at: f32, modal: bool, blur: bool) -> AnyElement {
    let heard = heard.clone();
    bind_layer(
        div()
            .absolute()
            .top(px(at))
            .left(px(at))
            .w(px(100.))
            .h(px(100.)),
        BindLayerOptions {
            modal,
            close_on_blur: blur,
            ..BindLayerOptions::new(move |reason, _, _| heard.borrow_mut().push((name, reason)))
        },
    )
}

impl Render for Page {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .child(layer("outer", &self.heard, 0., self.modal, self.blur))
            .children(
                self.inner
                    .then(|| layer("inner", &self.heard, 150., false, false)),
            )
    }
}

fn page(cx: &mut TestAppContext, inner: bool) -> (Heard, &mut gpui::VisualTestContext) {
    let heard = Heard::default();
    let seen = heard.clone();
    let (_, cx) = cx.add_window_view(move |_, _| Page {
        inner,
        modal: false,
        blur: true,
        heard: seen,
    });
    cx.simulate_resize(size(px(400.), px(400.)));
    cx.run_until_parked();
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
    let mut names: Vec<_> = heard.borrow().iter().map(|(name, _)| *name).collect();
    names.sort_unstable();
    assert_eq!(names, ["inner", "outer"]);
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
