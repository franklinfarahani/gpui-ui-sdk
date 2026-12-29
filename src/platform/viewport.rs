// Upstream `platform/viewport.ts`, and the keyboard logic of `platform/keyboard.ts`.

use gpui::{
    AnyElement, App, Bounds, Context, Edges, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Size, Subscription, Window, point, px, size,
};
use std::panic::Location;

fn rounded(value: Pixels) -> Pixels {
    px((f32::from(value) + 0.5).floor())
}

/// What [`bind_viewport`] reports, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewportState {
    /// The on-screen keyboard's height while a field has focus, zoomed in or not. 0 without one.
    pub keyboard: Pixels,
    /// How much of the layout viewport's bottom the keyboard covers: less while
    /// the page is panned, and 0 when the window resizes instead.
    #[doc(alias = "keyboardInset")]
    pub keyboard_inset: Pixels,
    /// The visual viewport's width: what's on screen.
    pub width: Pixels,
    /// The visual viewport's height: what's on screen, above the keyboard.
    pub height: Pixels,
    /// How far the visual viewport is scrolled down the layout viewport.
    #[doc(alias = "offsetTop")]
    pub offset_top: Pixels,
    /// How far the visual viewport is scrolled across the layout viewport.
    #[doc(alias = "offsetLeft")]
    pub offset_left: Pixels,
    /// The pinch-zoom scale, 1 when not zoomed.
    pub scale: f32,
    /// The safe-area insets around a notch, rounded corners or a home indicator.
    #[doc(alias = "safeArea")]
    pub safe_area: Edges<Pixels>,
}

impl ViewportState {
    /// What's on screen, in layout coordinates.
    pub(crate) fn visible(&self) -> Bounds<Pixels> {
        Bounds::new(
            point(self.offset_left, self.offset_top),
            size(self.width, self.height),
        )
    }

    fn of_window(window: &Window) -> Self {
        let viewport = window.viewport_size();
        Self {
            keyboard: px(0.),
            keyboard_inset: px(0.),
            width: viewport.width,
            height: viewport.height,
            offset_top: px(0.),
            offset_left: px(0.),
            scale: 1.,
            safe_area: Edges::default(),
        }
    }

    /// How far to lift an element resting at `bounds` so the keyboard doesn't
    /// cover it, as a negative y. `bounds` is read only while the keyboard is
    /// open, and an element below the layout viewport stays put.
    pub(crate) fn keyboard_lift(
        self,
        layout_height: Pixels,
        bounds: impl FnOnce() -> Bounds<Pixels>,
    ) -> Pixels {
        if self.keyboard <= px(0.) {
            return px(0.);
        }
        let bounds = bounds();
        if bounds.origin.y >= layout_height {
            return px(0.);
        }
        -rounded((bounds.bottom().min(layout_height) - self.visible().bottom()).max(px(0.)))
    }

    /// Whether the keyboard is open: it covers part of the page, or a field has
    /// it open. Upstream sets `data-keyboard`.
    #[must_use]
    pub fn keyboard_open(self) -> bool {
        self.keyboard > px(0.) || self.keyboard_inset > px(0.)
    }
}

/// A host's measurement of the visual viewport, in layout coordinates. GPUI
/// has no visual viewport or on-screen keyboard of its own, so a host that has
/// them, like a browser or a phone, reports them here.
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
    /// Safe area measured by the host for this window, before rounding.
    pub safe_area: Edges<Pixels>,
}

/// Why the host measured the visual viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewportEvent {
    /// Initial measurement, resize or pan.
    Geometry,
    /// Focus changed before the viewport could resize.
    Focus,
}

/// Follows the visual viewport and the keyboard of one host window across
/// geometry and focus changes, as upstream's `followKeyboard` does.
#[derive(Debug, Default)]
pub struct VisualViewport {
    before_keyboard: Option<Size<Pixels>>,
    outer_height: Option<Pixels>,
    page_scale: Option<f32>,
    state: Option<ViewportState>,
}

impl VisualViewport {
    /// The most recent state, for a newly attached observer.
    #[must_use]
    pub fn state(&self) -> Option<ViewportState> {
        self.state
    }

    /// Takes a measurement and returns the state only when it changed.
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
            keyboard,
            keyboard_inset,
            width: rounded(visible.size.width),
            height: rounded(visible.size.height),
            offset_top: rounded(visible.origin.y),
            offset_left: rounded(visible.origin.x),
            scale,
            safe_area: Edges {
                top: rounded(safe_area.top),
                right: rounded(safe_area.right),
                bottom: rounded(safe_area.bottom),
                left: rounded(safe_area.left),
            },
        };
        if self.state == Some(next) {
            return None;
        }
        self.state = Some(next);
        Some(next)
    }
}

/// Follows the window's viewport: `on_change` hears every change, and once at
/// the start, until the returned subscription drops. Upstream also writes the
/// values as CSS variables on an element.
#[doc(alias = "bindViewport")]
pub fn bind_viewport<T: 'static>(
    window: &mut Window,
    cx: &mut Context<T>,
    mut on_change: impl FnMut(ViewportState, &mut Window, &mut App) + 'static,
) -> Subscription {
    let mut last = ViewportState::of_window(window);
    on_change(last, window, cx);
    cx.observe_window_bounds(window, move |_, window, cx| {
        let next = ViewportState::of_window(window);
        if next != last {
            last = next;
            on_change(next, window, cx);
        }
    })
}

/// Keeps `el` above the on-screen keyboard, like a chat composer or a toolbar
/// at the bottom of the screen: while the keyboard is open, it lifts `el` by as
/// much of it as lies below what's on screen. An element below the layout
/// viewport stays put, and it's measured again on every frame, so scrolling
/// around it counts. `viewport` is what [`bind_viewport`] or a host's
/// [`VisualViewport`] reported.
#[track_caller]
#[doc(alias = "bindAvoidKeyboard")]
pub fn bind_avoid_keyboard(el: impl IntoElement, viewport: ViewportState) -> impl IntoElement {
    AvoidKeyboard {
        id: ElementId::CodeLocation(*Location::caller()),
        child: el.into_any_element(),
        viewport,
    }
}

struct AvoidKeyboard {
    id: ElementId,
    child: AnyElement,
    viewport: ViewportState,
}

impl Element for AvoidKeyboard {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let layout_height = window.viewport_size().height;
        let lift = self.viewport.keyboard_lift(layout_height, || bounds);
        window.with_element_offset(point(px(0.), lift), |window| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "platform")))]
mod tests;
