//! A popup beside its anchor: where it goes, how much room it has, and the
//! element that draws it above everything else.

use crate::{
    kernel::PartHandle,
    overlays::register_panel,
    position::{
        Align, PhysicalSide, Placement, Position, PositionOptions, Side, compute_placement,
        snap_origin,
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

/// Where a popup sits beside its anchor. Every popup's content takes these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupPosition {
    /// Which side of the anchor it opens on, when there is room.
    pub side: Side,
    /// How it lines up with the anchor along that side.
    pub align: Align,
    /// Gap between the anchor and the popup.
    pub side_offset: Pixels,
    /// Shift along the anchor.
    pub align_offset: Pixels,
    /// Clearance from the window's edges.
    pub collision_padding: Pixels,
    /// Clearance between an arrow and the popup's corners.
    pub arrow_padding: Pixels,
}

impl Default for PopupPosition {
    fn default() -> Self {
        let options = PositionOptions::default();
        Self {
            side: options.side,
            align: options.align,
            side_offset: options.side_offset,
            align_offset: options.align_offset,
            collision_padding: options.collision_padding,
            arrow_padding: options.arrow_padding,
        }
    }
}

impl PopupPosition {
    fn options(self) -> PositionOptions {
        PositionOptions {
            side: self.side,
            align: self.align,
            side_offset: self.side_offset,
            align_offset: self.align_offset,
            collision_padding: self.collision_padding,
            arrow_padding: self.arrow_padding,
            ..PositionOptions::default()
        }
    }
}

/// What a popup's styles can size it by. Upstream has CSS variables for these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupGeometry {
    /// The anchor's size, such as `--anchor-width`.
    pub anchor: Size<Pixels>,
    /// The room on the popup's side, such as `--available-height`.
    pub available: Size<Pixels>,
    /// The side the popup is on.
    pub side: PhysicalSide,
}

impl Default for PopupGeometry {
    fn default() -> Self {
        Self {
            anchor: Size::default(),
            available: Size::default(),
            side: PhysicalSide::Bottom,
        }
    }
}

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
    fn measure(&self, anchor: Bounds<Pixels>, view: Bounds<Pixels>, at: PopupPosition) {
        let placed = |height| {
            let popup = size(self.measured.get().width, height);
            compute_placement(anchor, popup, view, at.options())
        };
        let known = self.measured.get().height;
        let placement = if known > px(0.) {
            placed(known)
        } else {
            placed(view.size.height)
        };
        self.geometry.set(PopupGeometry {
            anchor: anchor.size,
            available: placement.available,
            side: placement.side,
        });
    }

    fn place(
        &self,
        anchor: Bounds<Pixels>,
        popup: Size<Pixels>,
        view: Bounds<Pixels>,
        at: PopupPosition,
    ) -> Option<Placement> {
        self.measured.set(popup);
        let update = self
            .position
            .borrow_mut()
            .update(Some(anchor), popup, view, at.options());
        let placement = update.placement?;
        self.geometry.set(PopupGeometry {
            side: placement.side,
            ..self.geometry.get()
        });
        Some(placement)
    }
}

type Build = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;
pub(crate) type Top = Box<dyn FnOnce(Size<Pixels>, &mut Window) -> Option<Pixels>>;
type Placed = Box<dyn FnOnce(&mut Window, &mut App) -> bool>;

/// Draws a popup's content above everything else. GPUI draws deferred elements
/// after the rest of the tree has its bounds, so the content is built then,
/// against where the anchor is in this frame.
pub(crate) struct PopupElement {
    pub anchor: Rc<PartHandle>,
    pub layout: Rc<PopupLayout>,
    pub at: PopupPosition,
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
        let (Some(anchor), Some(build)) = (self.anchor.bounds(), self.build.take()) else {
            return false;
        };
        let view = Bounds::new(Point::default(), window.viewport_size());
        if self.blocks {
            window.insert_hitbox(view, HitboxBehavior::BlockMouse);
        }
        self.layout.measure(anchor, view, self.at);
        let built_on = self.layout.geometry.get().side;
        let mut child = build(window, cx);
        let space = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let popup = child.layout_as_root(space, window, cx);
        let placement = self.layout.place(anchor, popup, view, self.at);
        // Styles that read the side were built for the one it guessed.
        self.layout
            .settled
            .set(self.layout.geometry.get().side == built_on);
        let mut origin = placement.map_or(anchor.origin, |placement| placement.origin);
        if let Some(top) = self.top.take().and_then(|top| top(popup, window)) {
            origin = point(origin.x, top);
        }
        if self.covers {
            origin = view.origin;
        }
        let origin = snap_origin(origin, window);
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
