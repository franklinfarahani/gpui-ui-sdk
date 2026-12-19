//! A popup beside its anchor: where it goes, how much room it has, and the
//! element that draws it above everything else.

use crate::{
    overlays::register_panel,
    platform::{
        Anchor, Placement, PopupGeometry, Position, PositionOptions, compute_placement, snap_origin,
    },
};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, HitboxBehavior,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, Size, Style, Window, deferred, point,
    px, size,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

/// What one popup remembers between frames.
#[derive(Debug, Default)]
pub(crate) struct PopupLayout {
    position: RefCell<Position>,
    measured: Cell<Size<Pixels>>,
    pub geometry: Cell<PopupGeometry>,
    pub bounds: Cell<Option<Bounds<Pixels>>>,
    /// Whether the popup is on the side its content was built for.
    pub settled: Cell<bool>,
}

impl PopupLayout {
    pub(crate) fn reset(&self) {
        self.position.take();
        self.measured.take();
        self.bounds.take();
    }

    // The side can't be known before the popup's size, and its size depends on
    // the room its side has. The last size decides, or else the larger side.
    fn measure(&self, anchor: Bounds<Pixels>, view: Bounds<Pixels>, at: &PositionOptions) {
        let known = self.measured.get().height;
        let popup = size(
            self.measured.get().width,
            if known > px(0.) {
                known
            } else {
                view.size.height
            },
        );
        let placement = compute_placement(anchor, popup, view, at);
        self.geometry
            .set(PopupGeometry::of(anchor, popup, placement, at));
    }

    fn place(
        &self,
        anchor: Bounds<Pixels>,
        popup: Size<Pixels>,
        view: Bounds<Pixels>,
        at: &PositionOptions,
    ) -> Option<Placement> {
        self.measured.set(popup);
        self.position
            .borrow_mut()
            .update(Some(anchor), popup, view, at)
            .placement
    }

    // Styles were built for the room the guess had; the rest follows where the
    // popup ended up.
    fn placed(
        &self,
        anchor: Bounds<Pixels>,
        popup: Size<Pixels>,
        placement: Placement,
        at: &PositionOptions,
    ) {
        self.geometry.set(PopupGeometry {
            available: self.geometry.get().available,
            ..PopupGeometry::of(anchor, popup, placement, at)
        });
    }
}

type Build = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;
pub(crate) type Top = Box<dyn FnOnce(Size<Pixels>, &mut Window) -> Option<Pixels>>;
type Placed = Box<dyn FnOnce(&mut Window, &mut App) -> bool>;

/// Draws a popup's content above everything else. GPUI draws deferred elements
/// after the rest of the tree has its bounds, so the content is built then,
/// against where the anchor is in this frame.
pub(crate) struct PopupElement {
    pub anchor: Anchor,
    pub layout: Rc<PopupLayout>,
    pub at: PositionOptions,
    /// A window position for the popup instead of the one beside the anchor,
    /// from its size once it has laid out.
    pub top: Option<Top>,
    /// Keeps the rest of the window from hearing the pointer.
    pub blocks: bool,
    /// Covers the window, for content that places itself, like a sheet.
    pub covers: bool,
    pub build: Option<Build>,
    /// Runs once the content has its bounds. The popup stays invisible in this
    /// frame when it returns false.
    pub placed: Option<Placed>,
    pub child: Option<AnyElement>,
}

impl PopupElement {
    pub(crate) fn into_popup(self) -> AnyElement {
        deferred(self).into_any_element()
    }
}

impl Element for PopupElement {
    type RequestLayoutState = ();
    type PrepaintState = bool;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            position: gpui::Position::Absolute,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let (Some(anchor), Some(build)) = (self.anchor.rect(), self.build.take()) else {
            return false;
        };
        let view = Bounds::new(Point::default(), window.viewport_size());
        if self.blocks {
            window.insert_hitbox(view, HitboxBehavior::BlockMouse);
        }
        self.layout.measure(anchor, view, &self.at);
        let built_on = self.layout.geometry.get().side;
        let mut child = build(window, cx);
        let space = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let popup = child.layout_as_root(space, window, cx);
        let placement = self.layout.place(anchor, popup, view, &self.at);
        let mut origin = placement.map_or(anchor.origin, |placement| placement.origin);
        if let Some(top) = self.top.take().and_then(|top| top(popup, window)) {
            origin = point(origin.x, top);
        }
        if self.covers {
            origin = view.origin;
        }
        let origin = snap_origin(origin, window);
        if let Some(placement) = placement {
            let placement = Placement {
                origin,
                ..placement
            };
            self.layout.placed(anchor, popup, placement, &self.at);
        }
        // Styles that read the side were built for the one it guessed.
        self.layout
            .settled
            .set(self.layout.geometry.get().side == built_on);
        let bounds = Bounds::new(origin, popup);
        self.layout.bounds.set(Some(bounds));
        register_panel(anchor, bounds, None, window, cx);
        child.prepaint_at(origin, window, cx);
        self.child = Some(child);
        self.placed.take().is_none_or(|placed| placed(window, cx))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        visible: &mut bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(child) = self.child.as_mut().filter(|_| *visible) {
            child.paint(window, cx);
        }
    }
}

/// Whether automatic popup presentation should use a sheet.
/// Supply the primary pointer's coarse-input capability from the host.
pub(crate) fn matches_sheet(window: &Window, coarse_pointer: bool) -> bool {
    matches_sheet_width(window.viewport_size().width, coarse_pointer)
}

/// Evaluates automatic sheet presentation for a measured viewport width.
pub(crate) fn matches_sheet_width(width: Pixels, coarse_pointer: bool) -> bool {
    coarse_pointer && width <= px(640.)
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "select")))]
#[test]
fn auto_sheet_requires_small_width_and_coarse_pointer() {
    assert!(matches_sheet_width(px(640.), true));
    assert!(!matches_sheet_width(px(640.01), true));
    assert!(!matches_sheet_width(px(320.), false));
}
