//! Popup placement and viewport measurements in GPUI window coordinates.

use gpui::{App, Bounds, Context, Edges, Pixels, Size, Subscription, Window, point, px, size};

fn rounded(value: Pixels) -> Pixels {
    px((f32::from(value) + 0.5).floor())
}

/// Visible window geometry and platform insets in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportState {
    /// Visible viewport bounds, including any pan from the layout origin.
    pub visible: Bounds<Pixels>,
    /// Height of the on-screen keyboard when its platform reports one.
    pub keyboard: Pixels,
    /// Portion of the layout viewport covered by the keyboard at the bottom.
    pub keyboard_inset: Pixels,
    /// Magnification of the visual viewport relative to its layout viewport.
    pub scale: f32,
    /// Insets around screen cutouts and system controls.
    pub safe_area: Edges<Pixels>,
}

/// A native host's visual viewport sample in layout coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualViewportSample {
    /// Visible bounds in layout pixels.
    pub visible: Bounds<Pixels>,
    /// Height of the layout viewport.
    pub layout_height: Pixels,
    /// Magnification relative to the layout viewport. Must be positive and finite.
    pub scale: f32,
    /// Host window height, used to recognize a window resize.
    pub outer_height: Pixels,
    /// Whether the host can show an on-screen keyboard.
    pub touch: bool,
    /// Whether the host's primary pointer is fine, as on a touch laptop.
    pub fine_pointer: bool,
    /// Whether an editable field has focus or focus is moving between fields.
    pub editing: bool,
    /// Safe area measured by the host for this window.
    pub safe_area: Edges<Pixels>,
}

/// Reason for sampling the visual viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportEvent {
    /// Initial measurement, resize or pan.
    Geometry,
    /// Focus changed before the viewport could resize.
    Focus,
}

/// Tracks the visual viewport of one host window across geometry and focus changes.
#[derive(Debug, Default)]
pub struct VisualViewport {
    before_keyboard: Option<Size<Pixels>>,
    outer_height: Option<Pixels>,
    page_scale: Option<f32>,
    state: Option<ViewportState>,
}

impl VisualViewport {
    /// Returns the most recent state, including for a newly attached observer.
    #[must_use]
    pub fn state(&self) -> Option<ViewportState> {
        self.state
    }

    /// Updates one shared measurement and returns a state only when it changes.
    pub fn update(
        &mut self,
        sample: VisualViewportSample,
        event: ViewportEvent,
    ) -> Option<ViewportState> {
        let VisualViewportSample {
            visible,
            layout_height,
            scale,
            outer_height,
            touch,
            fine_pointer,
            editing,
            safe_area,
        } = sample;
        let now = size(visible.size.width * scale, visible.size.height * scale);
        let mut before = self.before_keyboard.unwrap_or_else(|| {
            size(
                now.width,
                if editing {
                    layout_height * scale
                } else {
                    now.height
                },
            )
        });
        let width_changed = f32::from(now.width - before.width).abs() > 1.;
        if fine_pointer
            && !width_changed
            && self.outer_height.is_some_and(|old| old != outer_height)
        {
            before = now;
        }
        self.outer_height = Some(outer_height);

        let keyboard = if !touch {
            px(0.)
        } else if editing {
            if width_changed {
                before = size(now.width, layout_height * scale);
            }
            rounded((before.height - now.height) / scale).max(px(0.))
        } else {
            if event == ViewportEvent::Geometry {
                before = now;
            }
            px(0.)
        };
        self.before_keyboard = Some(before);

        if f32::from(visible.size.height - layout_height).abs() <= 1. {
            self.page_scale = Some(scale);
        }
        let covered = (layout_height - visible.bottom()).max(px(0.));
        let keyboard_inset = if keyboard > px(0.) {
            rounded(keyboard.min(covered))
        } else if scale > self.page_scale.unwrap_or(1.) + 0.01 {
            px(0.)
        } else {
            rounded(covered)
        };
        let next = ViewportState {
            visible,
            keyboard,
            keyboard_inset,
            scale,
            safe_area,
        };
        if self.state == Some(next) {
            return None;
        }
        self.state = Some(next);
        Some(next)
    }
}

impl ViewportState {
    /// Reads the visible bounds exposed by a GPUI desktop window.
    #[must_use]
    pub fn from_window(window: &Window) -> Self {
        Self {
            visible: Bounds::new(point(px(0.), px(0.)), window.viewport_size()),
            keyboard: px(0.),
            keyboard_inset: px(0.),
            scale: 1.,
            safe_area: Edges::default(),
        }
    }

    /// Gives the extra vertical translation needed to avoid the keyboard.
    ///
    /// Supply the element's resting bounds in layout coordinates. Measure them
    /// during layout or prepaint so enclosing scroll offsets are included. The
    /// callback is skipped when there is no measured keyboard.
    pub fn keyboard_lift(
        self,
        layout_height: Pixels,
        resting_bounds: impl FnOnce() -> Bounds<Pixels>,
    ) -> Pixels {
        if self.keyboard <= px(0.) {
            return px(0.);
        }
        let bounds = resting_bounds();
        if bounds.origin.y >= layout_height {
            return px(0.);
        }
        -rounded((bounds.bottom().min(layout_height) - self.visible.bottom()).max(px(0.)))
    }

    /// Whether a keyboard is reported or covers part of the viewport.
    #[must_use]
    pub fn keyboard_open(self) -> bool {
        self.keyboard > px(0.) || self.keyboard_inset > px(0.)
    }
}

/// Reports the initial viewport and subsequent changes until the subscription is dropped.
pub fn bind_viewport<T: 'static>(
    window: &mut Window,
    cx: &mut Context<T>,
    mut on_change: impl FnMut(ViewportState, &mut Window, &mut App) + 'static,
) -> Subscription {
    let mut last = ViewportState::from_window(window);
    on_change(last, window, cx);
    cx.observe_window_bounds(window, move |_, window, cx| {
        let next = ViewportState::from_window(window);
        if next != last {
            last = next;
            on_change(next, window, cx);
        }
    })
}

/// Whether automatic popup presentation should use a sheet.
/// Supply the primary pointer's coarse-input capability from the host.
#[must_use]
pub fn matches_sheet(window: &Window, coarse_pointer: bool) -> bool {
    matches_sheet_width(window.viewport_size().width, coarse_pointer)
}

/// Evaluates automatic sheet presentation for a measured viewport width.
#[must_use]
pub fn matches_sheet_width(width: Pixels, coarse_pointer: bool) -> bool {
    coarse_pointer && width <= px(640.)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "position")))]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    fn phone() -> VisualViewportSample {
        VisualViewportSample {
            visible: rect(0., 0., 400., 800.),
            layout_height: px(800.),
            scale: 1.,
            outer_height: px(900.),
            touch: true,
            fine_pointer: false,
            editing: false,
            safe_area: Edges::default(),
        }
    }

    #[test]
    fn visual_viewport_reports_pan_occlusion_and_pinch_zoom_once() {
        let mut viewport = VisualViewport::default();
        let initial = phone();
        let state = viewport.update(initial, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.visible, initial.visible);
        assert_eq!(state.scale, 1.);
        assert_eq!(state.keyboard, px(0.));
        assert_eq!(state.keyboard_inset, px(0.));
        assert!(!state.keyboard_open());

        let panned = VisualViewportSample {
            visible: rect(0., 100., 400., 400.),
            editing: true,
            ..initial
        };
        let state = viewport.update(panned, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.visible, panned.visible);
        assert_eq!(state.keyboard, px(400.));
        assert_eq!(state.keyboard_inset, px(300.));
        assert!(state.keyboard_open());
        assert_eq!(viewport.update(panned, ViewportEvent::Geometry), None);

        let zoomed = VisualViewportSample {
            visible: rect(0., 0., 400., 400.),
            scale: 2.,
            ..initial
        };
        let state = viewport.update(zoomed, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.keyboard, px(0.));
        assert_eq!(state.scale, 2.);
    }

    #[test]
    fn keyboard_survives_zoom_layout_resize_and_rotation() {
        let mut viewport = VisualViewport::default();
        let initial = phone();
        viewport.update(initial, ViewportEvent::Geometry);
        let zoomed = VisualViewportSample {
            visible: rect(0., 0., 400. / 1.15, 500. / 1.15),
            scale: 1.15,
            editing: true,
            ..initial
        };
        let state = viewport.update(zoomed, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.keyboard, px(261.));
        assert_eq!(state.keyboard_inset, px(261.));

        let state = viewport.update(initial, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.keyboard, px(0.));
        let shrunk = VisualViewportSample {
            visible: rect(0., 0., 400., 500.),
            layout_height: px(500.),
            editing: true,
            outer_height: px(600.),
            ..initial
        };
        let state = viewport.update(shrunk, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.keyboard, px(300.));
        assert_eq!(state.keyboard_inset, px(0.));

        let turned = VisualViewportSample {
            visible: rect(0., 0., 800., 150.),
            layout_height: px(400.),
            outer_height: px(450.),
            ..shrunk
        };
        let state = viewport.update(turned, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.keyboard, px(250.));
        assert!(state.keyboard_open());

        for (touch, fine_pointer) in [(true, true), (false, true)] {
            let mut viewport = VisualViewport::default();
            viewport.update(
                VisualViewportSample {
                    touch,
                    fine_pointer,
                    ..initial
                },
                ViewportEvent::Geometry,
            );
            let state = viewport
                .update(
                    VisualViewportSample {
                        touch,
                        fine_pointer,
                        ..shrunk
                    },
                    ViewportEvent::Geometry,
                )
                .unwrap();
            assert_eq!(state.keyboard, px(0.));
            assert!(!state.keyboard_open());
            assert_eq!(state.visible.size.height, px(500.));
        }
    }

    #[test]
    fn keyboard_focus_transitions_preserve_the_uncovered_measurement() {
        let mut viewport = VisualViewport::default();
        let initial = phone();
        viewport.update(initial, ViewportEvent::Geometry);
        let typing = VisualViewportSample {
            visible: rect(0., 0., 400., 500.),
            editing: true,
            ..initial
        };
        assert_eq!(
            viewport
                .update(typing, ViewportEvent::Geometry)
                .unwrap()
                .keyboard,
            px(300.)
        );
        assert_eq!(viewport.update(typing, ViewportEvent::Focus), None);
        assert!(viewport.state().unwrap().keyboard_open());

        let between = VisualViewportSample {
            editing: false,
            ..typing
        };
        assert_eq!(
            viewport
                .update(between, ViewportEvent::Focus)
                .unwrap()
                .keyboard,
            px(0.)
        );
        assert_eq!(
            viewport
                .update(typing, ViewportEvent::Focus)
                .unwrap()
                .keyboard,
            px(300.)
        );
        let blurred = viewport.update(between, ViewportEvent::Focus).unwrap();
        assert!(blurred.keyboard_open());
        let uncovered = VisualViewportSample {
            visible: rect(0., 300., 400., 500.),
            ..between
        };
        assert!(
            !viewport
                .update(uncovered, ViewportEvent::Geometry)
                .unwrap()
                .keyboard_open()
        );
        viewport.update(initial, ViewportEvent::Geometry);
        let typing_again = VisualViewportSample {
            visible: rect(0., 0., 400., 450.),
            ..typing
        };
        assert_eq!(
            viewport
                .update(typing_again, ViewportEvent::Geometry)
                .unwrap()
                .keyboard,
            px(350.)
        );
    }

    #[test]
    fn keyboard_lift_remeasures_scrolled_bounds_only_while_keyboard_is_measured() {
        let mut viewport = VisualViewport::default();
        let initial = phone();
        let closed = viewport.update(initial, ViewportEvent::Geometry).unwrap();
        assert_eq!(
            closed.keyboard_lift(px(800.), || panic!("measured while closed")),
            px(0.)
        );
        let samples = VisualViewportSample {
            visible: rect(0., 0., 400., 500.),
            editing: true,
            ..initial
        };
        let open = viewport.update(samples, ViewportEvent::Geometry).unwrap();
        assert_eq!(
            open.keyboard_lift(px(800.), || rect(0., 440., 400., 60.)),
            px(0.)
        );
        assert_eq!(
            open.keyboard_lift(px(800.), || rect(0., 540., 400., 60.)),
            px(-100.)
        );
        assert_eq!(
            open.keyboard_lift(px(800.), || rect(0., 740., 400., 60.)),
            px(-300.)
        );
        assert_eq!(
            open.keyboard_lift(px(800.), || rect(0., 900., 400., 60.)),
            px(0.)
        );

        let panned = VisualViewportSample {
            visible: rect(0., 100., 400., 500.),
            ..samples
        };
        let open = viewport.update(panned, ViewportEvent::Geometry).unwrap();
        assert_eq!(
            open.keyboard_lift(px(800.), || rect(0., 603., 400., 27.)),
            px(-30.)
        );
    }

    #[test]
    fn visual_viewport_distinguishes_page_zoom_from_pinch_zoom() {
        let mut viewport = VisualViewport::default();
        let initial = VisualViewportSample {
            scale: 1.15,
            ..phone()
        };
        viewport.update(initial, ViewportEvent::Geometry);
        let short = VisualViewportSample {
            visible: rect(0., 0., 400., 500.),
            ..initial
        };
        let state = viewport.update(short, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.keyboard, px(0.));
        assert_eq!(state.keyboard_inset, px(300.));
        viewport.update(initial, ViewportEvent::Geometry);
        let state = viewport
            .update(
                VisualViewportSample {
                    editing: true,
                    ..short
                },
                ViewportEvent::Geometry,
            )
            .unwrap();
        assert_eq!(state.keyboard, px(300.));
        assert_eq!(state.keyboard_inset, px(300.));

        let mut viewport = VisualViewport::default();
        viewport.update(phone(), ViewportEvent::Geometry);
        let pinch = VisualViewportSample {
            visible: rect(0., 300., 200., 400.),
            scale: 2.,
            ..phone()
        };
        let state = viewport.update(pinch, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.visible, pinch.visible);
        assert_eq!(state.keyboard_inset, px(0.));
    }

    #[test]
    fn panned_keyboard_can_open_without_covering_the_layout() {
        let mut viewport = VisualViewport::default();
        let initial = VisualViewportSample {
            visible: rect(0., 0., 400., 664.),
            layout_height: px(664.),
            ..phone()
        };
        viewport.update(initial, ViewportEvent::Geometry);
        let panned = VisualViewportSample {
            visible: rect(0., 312., 400., 352.),
            layout_height: px(352.),
            editing: true,
            ..initial
        };
        let state = viewport.update(panned, ViewportEvent::Geometry).unwrap();
        assert_eq!(state.keyboard_inset, px(0.));
        assert!(state.keyboard_open());
        viewport.update(
            VisualViewportSample {
                editing: false,
                ..panned
            },
            ViewportEvent::Focus,
        );
        let state = viewport.update(initial, ViewportEvent::Geometry).unwrap();
        assert!(!state.keyboard_open());
    }

    #[gpui::test]
    fn binds_native_viewport_until_subscription_drops(cx: &mut gpui::TestAppContext) {
        use gpui::{IntoElement, Render, div};
        use std::{cell::RefCell, rc::Rc};

        struct View(Option<Subscription>);

        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }

        let updates = Rc::new(RefCell::new(Vec::new()));
        let samples = updates.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            View(Some(bind_viewport(window, cx, move |viewport, _, _| {
                samples.borrow_mut().push(viewport);
            })))
        });
        assert_eq!(updates.borrow().len(), 1);
        let resized = size(px(400.), px(300.));
        cx.simulate_resize(resized);
        cx.run_until_parked();
        assert_eq!(updates.borrow().len(), 2);
        assert_eq!(updates.borrow()[1].visible.size, resized);
        cx.simulate_resize(resized);
        cx.run_until_parked();
        assert_eq!(updates.borrow().len(), 2);
        view.update(cx, |view, _| drop(view.0.take()));
        cx.simulate_resize(size(px(500.), px(350.)));
        cx.run_until_parked();
        assert_eq!(updates.borrow().len(), 2);
    }

    #[test]
    fn auto_sheet_requires_small_width_and_coarse_pointer() {
        assert!(matches_sheet_width(px(640.), true));
        assert!(!matches_sheet_width(px(640.01), true));
        assert!(!matches_sheet_width(px(320.), false));
    }
}
