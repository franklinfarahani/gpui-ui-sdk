//! Scrollable, resizable, paged, and timeline views.

mod carousel;
mod resizable;
mod scroll;
mod waterfall;

pub use carousel::*;
pub use resizable::*;
pub use scroll::*;
pub use waterfall::*;

use gpui::accesskit::{Action, Orientation as AccessibleOrientation, Role};
use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels, Point,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div,
};
use std::rc::Rc;

/// Builds fresh element content for a pane on each render.
#[derive(Clone)]
pub struct PaneContent(Rc<PaneFactory>);

impl std::fmt::Debug for PaneContent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PaneContent").finish_non_exhaustive()
    }
}

type PaneFactory = dyn Fn(&mut Window, &mut gpui::App) -> AnyElement;

impl PaneContent {
    /// Wraps an element factory or a closure returning a GPUI entity.
    pub fn new<E: IntoElement>(
        render: impl Fn(&mut Window, &mut gpui::App) -> E + 'static,
    ) -> Self {
        Self(Rc::new(move |window, cx| {
            render(window, cx).into_any_element()
        }))
    }

    fn render(&self, window: &mut Window, cx: &mut gpui::App) -> AnyElement {
        (self.0)(window, cx)
    }
}

/// The direction in which a pane lays out or moves its content.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PaneAxis {
    /// Left to right.
    #[default]
    Horizontal,
    /// Top to bottom.
    Vertical,
}

impl PaneAxis {
    fn coordinate(self, point: Point<Pixels>) -> Pixels {
        match self {
            Self::Horizontal => point.x,
            Self::Vertical => point.y,
        }
    }

    fn dimension(self, size: gpui::Size<Pixels>) -> Pixels {
        match self {
            Self::Horizontal => size.width,
            Self::Vertical => size.height,
        }
    }

    fn orientation(self) -> AccessibleOrientation {
        match self {
            Self::Horizontal => AccessibleOrientation::Horizontal,
            Self::Vertical => AccessibleOrientation::Vertical,
        }
    }

    fn direction(self, key: &str) -> Option<isize> {
        match (self, key) {
            (Self::Horizontal, "left") | (Self::Vertical, "up") => Some(-1),
            (Self::Horizontal, "right") | (Self::Vertical, "down") => Some(1),
            _ => None,
        }
    }

    fn flex(self, element: Div) -> Div {
        match self {
            Self::Horizontal => element.flex().flex_row(),
            Self::Vertical => element.flex().flex_col(),
        }
    }

    fn scroll(self, element: Stateful<Div>) -> Stateful<Div> {
        match self {
            Self::Horizontal => element.overflow_x_scroll(),
            Self::Vertical => element.overflow_y_scroll(),
        }
    }
}

fn button<T: 'static>(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    content: impl IntoElement,
    enabled: bool,
    cx: &Context<T>,
    activate: impl Fn(&mut T, &mut Context<T>) + 'static,
) -> Stateful<Div> {
    let palette = crate::theme::Palette::get(cx);
    let activate = Rc::new(activate);
    let accessible = activate.clone();
    let entity = cx.weak_entity();
    let mut element = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .child(content);
    if enabled {
        element = element
            .focusable()
            .tab_stop(true)
            .cursor_pointer()
            .focus(|style| style.bg(gpui::rgb(palette.highlight)))
            .on_click(cx.listener(move |this, _, _, cx| activate(this, cx)))
            .on_a11y_action(Action::Click, move |_, _, cx| {
                let _ = entity.update(cx, |this, cx| accessible(this, cx));
            });
    } else {
        element = element.aria_description("Unavailable").opacity(0.5);
    }
    element
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "panes")))]
mod tests {
    use super::*;
    use gpui::{Focusable, Modifiers, MouseButton, TestAppContext, point, px};

    fn content(label: &'static str) -> PaneContent {
        PaneContent::new(move |_, _| div().child(label))
    }

    #[gpui::test]
    fn scroll_area_uses_measured_child_extent(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ScrollArea::new(
                "Log",
                PaneAxis::Vertical,
                PaneContent::new(|_, _| div().h(px(3000.)).child("Log entry")),
                cx,
            )
        });
        cx.update(|window, app| view.read(app).focus_handle(app).focus(window, app));
        let handle = view.read_with(cx, |view, _| view.scroll_handle());
        cx.simulate_keystrokes("end");
        assert!(handle.max_offset().y > px(0.));
        assert_eq!(handle.offset().y, -handle.max_offset().y);
        view.update(cx, |view, cx| {
            let end = handle.max_offset().y;
            view.scroll_to(end - px(2.), cx);
            assert!(!view.is_at_end());
            view.scroll_to(end - px(0.75), cx);
            assert!(view.is_at_end());
            view.scroll_to(px(0.75), cx);
            assert!(view.is_at_start());
        });
        cx.simulate_keystrokes("home");
        assert_eq!(handle.offset().y, px(0.));
        let viewport = cx.update(|window, _| window.viewport_size());
        let track = point(viewport.width - px(6.), viewport.height * 0.8);
        cx.simulate_mouse_move(track, None, Modifiers::default());
        cx.simulate_click(track, Modifiers::default());
        assert!(handle.offset().y < px(0.));
        view.update(cx, |view, cx| view.set_stick_to_end(true, cx));
        view.update(cx, |view, cx| {
            view.set_content(
                PaneContent::new(|_, _| div().h(px(3500.)).child("Appended entry")),
                cx,
            )
        });
        assert_eq!(handle.offset().y, -handle.max_offset().y);
    }

    #[gpui::test]
    fn two_axis_scroll_keeps_offsets_independent(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            ScrollArea::new_both(
                "Map",
                PaneContent::new(|_, _| div().size(px(3000.)).child("Map tile")),
                cx,
            )
        });
        cx.update(|window, app| view.read(app).focus_handle(app).focus(window, app));
        let handle = view.read_with(cx, |view, _| view.scroll_handle());
        cx.simulate_keystrokes("right down");
        assert_eq!(handle.offset(), point(px(-40.), px(-40.)));
        cx.simulate_keystrokes("end");
        assert_eq!(handle.offset(), point(px(-40.), -handle.max_offset().y));
    }

    #[gpui::test]
    fn constrained_splitter_cascades_into_the_next_panel(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut middle = ResizablePanel::new("Middle", content("Middle child"));
            middle.min_size = 30.;
            middle.default_size = Some(30.);
            let mut first = ResizablePanel::new("First", content("First child"));
            first.default_size = Some(30.);
            Resizable::new(
                PaneAxis::Horizontal,
                vec![
                    first,
                    middle,
                    ResizablePanel::new("Last", content("Last child")),
                ],
                cx,
            )
        });
        cx.update(|window, app| view.read(app).focus_handle(app).focus(window, app));
        cx.simulate_keystrokes("shift-right");
        assert_eq!(
            view.read_with(cx, |view, _| view.layout().to_vec()),
            [40., 30., 30.]
        );
    }

    #[gpui::test]
    fn splitter_touch_emits_live_layout_and_commits_on_release(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            Resizable::new(
                PaneAxis::Horizontal,
                vec![
                    ResizablePanel::new("Left", content("Left")),
                    ResizablePanel::new("Right", content("Right")),
                ],
                cx,
            )
        });
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = events.clone();
        let _subscription = cx.update(|_, app| {
            app.subscribe(&view, move |_, event: &ResizableLayout, _| {
                recorded
                    .borrow_mut()
                    .push((event.committed, event.sizes.clone()));
            })
        });
        let width = cx.update(|window, app| {
            window.draw(app).clear(app);
            window.viewport_size().width
        });
        let start = point(width / 2., px(25.));
        let end = start + point((width - px(8.)) * 0.1, px(0.));
        let send = |cx: &mut gpui::VisualTestContext, phase, position| {
            cx.simulate_event(gpui::TouchEvent {
                id: gpui::TouchId(1),
                phase,
                position,
                ..Default::default()
            });
        };
        send(cx, gpui::TouchPhase::Started, start);
        assert!(events.borrow().is_empty());
        send(cx, gpui::TouchPhase::Moved, start + (end - start) / 2.);
        send(cx, gpui::TouchPhase::Moved, end);
        let moved = events.borrow().clone();
        assert_eq!(moved.len(), 2);
        for ((committed, sizes), expected) in moved.iter().zip([[55., 45.], [60., 40.]]) {
            assert!(!committed);
            for (actual, expected) in sizes.iter().zip(expected) {
                assert!((actual - expected).abs() < 0.001);
            }
        }
        send(cx, gpui::TouchPhase::Ended, end);
        let events = events.borrow();
        assert_eq!(events.len(), 3);
        assert_eq!(events[2], (true, moved[1].1.clone()));
    }

    #[gpui::test]
    fn panels_at_zero_minimum_accept_excess_from_a_bounded_neighbor(cx: &mut TestAppContext) {
        let (panes, cx) = cx.add_window_view(|_, cx| {
            let panels = [20., 20., 70.]
                .into_iter()
                .enumerate()
                .map(|(i, max)| {
                    let mut panel = ResizablePanel::new(i.to_string(), content("Pane"));
                    panel.max_size = max;
                    if i < 2 {
                        panel.collapsed_size = Some(0.);
                    }
                    panel
                })
                .collect();
            Resizable::new(PaneAxis::Horizontal, panels, cx)
        });
        panes.update(cx, |panes, cx| {
            panes.set_layout(&[0., 0., 100.], cx);
            assert_eq!(panes.layout(), [20., 10., 70.]);
        });
    }

    #[gpui::test]
    fn splitter_fits_scaled_bounds_and_collapsed_layouts(app: &mut TestAppContext) {
        let (view, cx) = app.add_window_view(|_, cx| {
            Resizable::new(
                PaneAxis::Horizontal,
                vec![
                    ResizablePanel::new("A", content("A")),
                    ResizablePanel::new("B", content("B")),
                ],
                cx,
            )
        });
        view.update(cx, |split, cx| {
            split.set_layout(&[1., 3.], cx);
            assert_eq!(split.layout(), [25., 75.]);
        });
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut a = ResizablePanel::new("A", content("A"));
            a.max_size = 66.7;
            let mut b = ResizablePanel::new("B", content("B"));
            b.min_size = 20.;
            b.collapsed_size = Some(0.);
            Resizable::new(PaneAxis::Horizontal, vec![a, b], cx)
        });
        view.update(cx, |split, cx| {
            split.set_layout(&[50., 50.], cx);
            assert_eq!(split.layout(), [50., 50.]);
            split.set_layout(&[100., 0.], cx);
            assert_eq!(split.layout(), [66.7, 100. - 66.7]);
        });
    }

    #[gpui::test]
    fn controlled_splitter_groups_key_repeats_until_release(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut pane = Resizable::new(
                PaneAxis::Horizontal,
                ["Left", "Right"]
                    .map(|label| ResizablePanel::new(label, content(label)))
                    .into(),
                cx,
            );
            pane.set_controlled(true);
            pane
        });
        let commits = std::rc::Rc::new(std::cell::Cell::new(0));
        let observed = commits.clone();
        let _events = cx.update(|_, app| {
            app.subscribe(&view, move |pane, event: &ResizableLayout, app| {
                if event.committed {
                    observed.set(observed.get() + 1)
                } else {
                    pane.update(app, |pane, cx| pane.set_layout(&event.sizes, cx))
                }
            })
        });
        cx.update(|window, app| view.read(app).focus_handle(app).focus(window, app));
        cx.simulate_keystrokes("right right right");
        assert_eq!(view.read_with(cx, |view, _| view.layout()[0]), 53.);
        assert_eq!(commits.get(), 0);
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("right").unwrap(),
        });
        assert_eq!(commits.get(), 1);
    }

    #[gpui::test]
    fn controlled_splitter_commits_only_when_owner_applies_latest_drag(app: &mut TestAppContext) {
        let clock = app.executor();
        let (view, cx) = app.add_window_view(|_, cx| {
            let mut pane = Resizable::new(
                PaneAxis::Horizontal,
                ["Left", "Right"]
                    .map(|label| ResizablePanel::new(label, content(label)))
                    .into(),
                cx,
            );
            pane.set_controlled(true);
            pane
        });
        let storage = cx.update(|_, app| crate::platform::ValueStorage::session(app));
        let key = "ui-sdk-resizable:controlled";
        view.update(cx, |view, cx| {
            assert!(view.set_auto_save(storage.clone(), "controlled", &["left", "right"], cx));
        });
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let recorded = events.clone();
        let _subscription = cx.update(|_, app| {
            app.subscribe(&view, move |_, event: &ResizableLayout, _| {
                recorded.borrow_mut().push(event.clone());
            })
        });
        let width = cx.update(|window, app| {
            window.draw(app).clear(app);
            window.viewport_size().width
        });
        let start = point(width / 2., px(25.));
        let move_to = |cx: &mut gpui::VisualTestContext, fraction| {
            let position = start + point((width - px(8.)) * fraction, px(0.));
            cx.simulate_mouse_move(position, MouseButton::Left, Modifiers::default());
            position
        };
        cx.simulate_mouse_move(start, None, Modifiers::default());
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        move_to(cx, 0.05);
        let first = events.borrow()[0].clone();
        assert!(!first.committed);
        assert!((first.sizes[0] - 55.).abs() < 0.001);
        assert_eq!(
            view.read_with(cx, |view, _| view.layout().to_vec()),
            [50., 50.]
        );
        view.update(cx, |view, cx| view.set_layout(&first.sizes, cx));

        let end = move_to(cx, 0.1);
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert_eq!(events.borrow().len(), 2);
        let last = events.borrow()[1].clone();
        assert!(!last.committed);
        assert!((last.sizes[0] - 60.).abs() < 0.001);
        assert_eq!(
            view.read_with(cx, |view, _| view.layout().to_vec()),
            first.sizes
        );
        assert!(storage.read_with(cx, |store, _| store.get::<serde_json::Value>(key).is_none()));
        view.update(cx, |view, cx| view.set_layout(&last.sizes, cx));
        assert_eq!(events.borrow().len(), 3);
        assert_eq!(
            events.borrow()[2],
            ResizableLayout {
                committed: true,
                sizes: last.sizes
            }
        );

        let saved = storage.read_with(cx, |store, _| store.get::<serde_json::Value>(key).unwrap());
        assert_eq!(
            saved["[\"left\",\"right\"]"],
            serde_json::json!(events.borrow()[2].sizes)
        );

        cx.simulate_keystrokes("alt-right ctrl-right cmd-right");
        assert_eq!(events.borrow().len(), 3);
        cx.simulate_keystrokes("right");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("right").unwrap(),
        });
        let ignored = events.borrow()[3].clone();
        assert!(!ignored.committed);
        assert!((ignored.sizes[0] - 61.).abs() < 0.001);
        cx.run_until_parked();
        clock.advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
        view.update(cx, |view, cx| view.set_layout(&ignored.sizes, cx));
        assert_eq!(events.borrow().len(), 4);
        assert_eq!(
            storage.read_with(cx, |store, _| store.get::<serde_json::Value>(key).unwrap()),
            saved
        );

        cx.update(|window, app| window.draw(app).clear(app));
        let start = point((width - px(8.)) * 0.61 + px(4.), px(25.));
        cx.simulate_mouse_move(start, None, Modifiers::default());
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        let end = start + point((width - px(8.)) * 0.1, px(0.));
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        let accepted = events.borrow()[4].clone();
        view.update(cx, |view, cx| view.set_layout(&accepted.sizes, cx));
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert_eq!(events.borrow().len(), 6);
        assert_eq!(events.borrow()[5], ignored);
        view.update(cx, |view, cx| view.set_layout(&ignored.sizes, cx));

        cx.update(|window, app| window.draw(app).clear(app));
        cx.simulate_mouse_move(start, None, Modifiers::default());
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
        assert_eq!(events.borrow().len(), 7);
        assert_eq!(
            view.read_with(cx, |view, _| view.layout().to_vec()),
            ignored.sizes
        );
        cx.run_until_parked();
        clock.advance_clock(std::time::Duration::from_millis(100));
        cx.run_until_parked();
        view.update(cx, |view, cx| view.set_layout(&[65., 35.], cx));
        assert_eq!(events.borrow().len(), 7);
        assert_eq!(
            storage.read_with(cx, |store, _| store.get::<serde_json::Value>(key).unwrap()),
            saved
        );
    }

    #[gpui::test]
    fn splitter_resizes_with_keyboard_and_pointer(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut left = ResizablePanel::new("Left pane", content("Left child"));
            left.min_size = 20.;
            left.collapsed_size = Some(0.);
            Resizable::new(
                PaneAxis::Horizontal,
                vec![
                    left,
                    ResizablePanel::new("Right pane", content("Right child")),
                ],
                cx,
            )
        });
        cx.simulate_accessibility_activation();
        cx.update(|window, app| view.read(app).focus_handle(app).focus(window, app));
        cx.simulate_keystrokes("shift-right");
        assert_eq!(
            view.read_with(cx, |view, _| view.layout().to_vec()),
            [60., 40.]
        );
        cx.simulate_keystrokes("enter");
        assert_eq!(
            view.read_with(cx, |view, _| view.layout().to_vec()),
            [0., 100.]
        );
        cx.simulate_keystrokes("enter");
        assert_eq!(
            view.read_with(cx, |view, _| view.layout().to_vec()),
            [60., 40.]
        );

        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(tree.contains("Splitter"));
        let width = cx.update(|window, _| window.viewport_size().width);
        let start = point((width - px(8.)) * 0.6 + px(4.), px(25.));
        let destination = start + point(px(40.), px(0.));
        cx.simulate_mouse_move(start, None, Modifiers::default());
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(destination, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(destination, MouseButton::Left, Modifiers::default());
        assert!(view.read_with(cx, |view, _| view.layout()[0]) > 60.);
    }

    #[gpui::test]
    fn carousel_groups_slides_and_wraps_on_the_chosen_axis(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let slides = ["First", "Second", "Third"]
                .map(|label| CarouselSlide::new(label, content(label)))
                .into();
            let mut carousel = Carousel::new("Slides", PaneAxis::Vertical, slides, cx);
            carousel.set_slides_per_page(std::num::NonZeroUsize::new(2).unwrap(), cx);
            carousel.set_transition_duration(std::time::Duration::ZERO, cx);
            carousel.set_looping(true, cx);
            carousel
        });
        cx.simulate_accessibility_activation();
        cx.update(|window, app| view.read(app).focus_handle(app).focus(window, app));
        cx.simulate_keystrokes("right");
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        cx.simulate_keystrokes("up");
        assert_eq!(view.read_with(cx, |view, _| view.page()), 1);
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(tree.contains("Third (3/3)"));
        assert!(!tree.contains("First (1/3)"));
        cx.simulate_keystrokes("down");
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        view.update(cx, |view, cx| view.set_looping(false, cx));
        cx.simulate_keystrokes("up");
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(view.read_with(cx, |view, _| view.page()), 0);
        cx.update(|window, app| window.focus_next(app));
        cx.simulate_keystrokes("enter");
        cx.simulate_event(gpui::KeyUpEvent {
            keystroke: gpui::Keystroke::parse("enter").unwrap(),
        });
        assert_eq!(view.read_with(cx, |view, _| view.page()), 1);
        cx.simulate_keystrokes("down");
        assert_eq!(view.read_with(cx, |view, _| view.page()), 1);
    }

    #[gpui::test]
    fn waterfall_expands_and_selects_a_nested_interval(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut request = WaterfallItem::new("request", "Request", 0., 5.);
            request
                .children
                .push(WaterfallItem::new("db", "Database", 1., 2.));
            Waterfall::new("Request timeline", vec![request], cx)
        });
        cx.simulate_accessibility_activation();
        cx.update(|window, app| view.read(app).focus_handle(app).focus(window, app));
        cx.simulate_keystrokes("right down enter");
        assert_eq!(
            view.read_with(cx, |view, _| view.selection().cloned()),
            Some(SharedString::from("db"))
        );
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(tree.contains("Database"));
        cx.simulate_keystrokes("left left");
        let tree = cx.update(|window, _| window.debug_a11y_tree_json().unwrap());
        assert!(!tree.contains("Database"));
    }
}
