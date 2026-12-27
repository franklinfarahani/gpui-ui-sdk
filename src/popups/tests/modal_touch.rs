use super::*;
use gpui::{
    Bounds, Entity, FocusHandle, Pixels, Point, ScrollHandle, TouchEvent, TouchId, TouchPhase,
    VisualTestContext, point, prelude::*, px,
};
use std::cell::Cell;

struct TouchPanel {
    popup: PopupController,
    focus: FocusHandle,
    name: &'static str,
    child: Option<Entity<Self>>,
    clicks: Rc<RefCell<Vec<&'static str>>>,
    scroll: ScrollHandle,
    page_scrolls: usize,
    button: Rc<Cell<Bounds<Pixels>>>,
    icon: Rc<Cell<Bounds<Pixels>>>,
}

impl Render for TouchPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.name;
        let clicks = self.clicks.clone();
        let scroll = self.scroll.clone();
        let child = self.child.clone();
        let button = self.button.clone();
        let icon = self.icon.clone();
        let content = popup_content(
            &self.popup,
            self.focus.clone(),
            PopupContentProps::default(),
            window,
            cx,
            move |_| {
                let clicks = clicks.clone();
                let button = button.clone();
                let icon = icon.clone();
                div()
                    .on_children_prepainted(move |bounds, _, _| button.set(bounds[1]))
                    .w(px(220.))
                    .child(
                        div()
                            .id("scroll")
                            .w(px(200.))
                            .h(px(100.))
                            .track_scroll(&scroll)
                            .overflow_y_scroll()
                            .child(div().h(px(500.)).child("Scrollable content")),
                    )
                    .child(
                        div()
                            .on_children_prepainted(move |bounds, _, _| icon.set(bounds[0]))
                            .id("action")
                            .role(gpui::Role::Button)
                            .w(px(160.))
                            .h(px(80.))
                            .on_click(move |_, _, _| clicks.borrow_mut().push(name))
                            .child(div().size(px(28.)).child("+")),
                    )
                    .children(child.clone())
            },
        );
        div()
            .size_full()
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .on_scroll(cx.listener(|panel, _, _, _| panel.page_scrolls += 1)),
            )
            .children(content)
    }
}

fn modal(cx: &mut TestAppContext, nested: bool) -> (Entity<TouchPanel>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|_, cx| {
        let clicks = Rc::new(RefCell::new(Vec::new()));
        let panel = |name, child, cx: &mut Context<TouchPanel>| TouchPanel {
            popup: create_popup(DIALOG_PRESET, None, Some(true)),
            focus: cx.focus_handle(),
            name,
            child,
            clicks: clicks.clone(),
            scroll: ScrollHandle::new(),
            page_scrolls: 0,
            button: Rc::default(),
            icon: Rc::default(),
        };
        let child = nested.then(|| cx.new(|cx| panel("inner", None, cx)));
        panel("outer", child, cx)
    });
    crate::testing::settle(cx);
    (view, cx)
}

fn gesture(cx: &mut VisualTestContext, start: Point<Pixels>, moves: &[f32]) {
    let mut send = |phase, dy| {
        cx.simulate_event(TouchEvent {
            id: TouchId(1),
            phase,
            position: start + point(px(0.), px(dy)),
            ..Default::default()
        })
    };
    send(TouchPhase::Started, 0.);
    for &dy in moves {
        send(TouchPhase::Moved, dy);
    }
    send(TouchPhase::Ended, moves.last().copied().unwrap_or_default());
    crate::testing::settle(cx);
}

#[gpui::test]
fn modal_button_and_icon_wobbling_taps_activate_once(cx: &mut TestAppContext) {
    let (view, cx) = modal(cx, false);
    let clicks = view.read_with(cx, |panel, _| panel.clicks.clone());
    let button = view.read_with(cx, |panel, _| panel.button.get()).center();
    gesture(cx, button, &[2.]);
    assert_eq!(*clicks.borrow(), ["outer"]);
    let icon = view.read_with(cx, |panel, _| panel.icon.get()).center();
    gesture(cx, icon, &[2.]);
    assert_eq!(*clicks.borrow(), ["outer", "outer"]);
    gesture(cx, button, &[]);
    assert_eq!(*clicks.borrow(), ["outer", "outer", "outer"]);
}

#[gpui::test]
fn modal_button_drag_neither_activates_nor_scrolls_the_page(cx: &mut TestAppContext) {
    let (view, cx) = modal(cx, false);
    let button = view.read_with(cx, |panel, _| panel.button.get());
    assert!(button.contains(&(button.center() + point(px(0.), px(30.)))));
    gesture(cx, button.center(), &[2., 30.]);
    view.read_with(cx, |panel, _| {
        assert!(panel.clicks.borrow().is_empty());
        assert_eq!(panel.page_scrolls, 0);
        assert!(panel.popup.is_open());
    });

    let popup = view.read_with(cx, |panel, _| panel.popup.clone());
    cx.update(|w, cx| assert!(popup.set_open(false, Default::default(), w, cx)));
    crate::testing::settle(cx);
    gesture(cx, button.center(), &[2., 30.]);
    assert!(view.read_with(cx, |panel, _| panel.page_scrolls > 0));
}

#[gpui::test]
fn top_modal_owns_the_wobbling_tap_with_two_modals_open(cx: &mut TestAppContext) {
    let (view, cx) = modal(cx, true);
    let button = view
        .read_with(cx, |panel, cx| {
            panel.child.as_ref().unwrap().read(cx).button.get()
        })
        .center();
    gesture(cx, button, &[2.]);
    view.read_with(cx, |panel, cx| {
        assert!(panel.popup.is_open());
        assert!(panel.child.as_ref().unwrap().read(cx).popup.is_open());
        assert_eq!(*panel.clicks.borrow(), ["inner"]);
    });
}

#[gpui::test]
fn modal_touch_scroll_leaves_the_next_wobbling_tap_intact(cx: &mut TestAppContext) {
    let (view, cx) = modal(cx, false);
    let scroll = view.read_with(cx, |panel, _| panel.scroll.clone());
    let text = scroll.bounds().center();
    assert_eq!(scroll.offset().y, px(0.));
    // Hold at the end of the pan for GPUI's 20-sample velocity history.
    // A fling would reserve the next touch to stop momentum.
    gesture(cx, text, &[-35.; 21]);
    assert!(scroll.offset().y < px(0.));
    let button = view.read_with(cx, |panel, _| panel.button.get()).center();
    gesture(cx, button, &[2.]);
    view.read_with(cx, |panel, _| assert_eq!(*panel.clicks.borrow(), ["outer"]));
}
