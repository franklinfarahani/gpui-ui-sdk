// Upstream `platform/position.ts` and `platform/sides.ts`.

use crate::kernel::PartHandle;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Point, Size, Style, Window, deferred, point,
    px, size,
};
use std::{
    any::Any,
    cell::Cell,
    panic::Location,
    rc::{Rc, Weak},
};

/// Preferred popup side, including reading-direction-relative sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    /// Above the anchor.
    #[doc(alias = "top")]
    Top,
    /// Below the anchor.
    #[default]
    #[doc(alias = "bottom")]
    Bottom,
    /// Left of the anchor.
    #[doc(alias = "left")]
    Left,
    /// Right of the anchor.
    #[doc(alias = "right")]
    Right,
    /// At the inline start.
    #[doc(alias = "start")]
    Start,
    /// At the inline end.
    #[doc(alias = "end")]
    End,
    /// Alias for inline start.
    #[doc(alias = "inline-start")]
    InlineStart,
    /// Alias for inline end.
    #[doc(alias = "inline-end")]
    InlineEnd,
}

/// Resolved popup side in window coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhysicalSide {
    /// Above.
    Top,
    /// Below.
    Bottom,
    /// Left.
    Left,
    /// Right.
    Right,
}

impl Side {
    /// Resolves logical sides in the given reading direction.
    #[must_use]
    pub(crate) fn physical(self, rtl: bool) -> PhysicalSide {
        match self {
            Self::Top => PhysicalSide::Top,
            Self::Bottom => PhysicalSide::Bottom,
            Self::Left => PhysicalSide::Left,
            Self::Right => PhysicalSide::Right,
            Self::Start | Self::InlineStart if rtl => PhysicalSide::Right,
            Self::End | Self::InlineEnd if rtl => PhysicalSide::Left,
            Self::Start | Self::InlineStart => PhysicalSide::Left,
            Self::End | Self::InlineEnd => PhysicalSide::Right,
        }
    }
}

impl PhysicalSide {
    fn vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }

    fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    fn before(self) -> bool {
        matches!(self, Self::Top | Self::Left)
    }
}

/// How a popup lines up along the side it opens on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// Lines up with the anchor's start.
    #[default]
    #[doc(alias = "start")]
    Start,
    /// Centered on the anchor.
    #[doc(alias = "center")]
    Center,
    /// Lines up with the anchor's end.
    #[doc(alias = "end")]
    End,
}

impl Align {
    fn physical(self, reversed: bool) -> Self {
        match (self, reversed) {
            (Self::Start, true) => Self::End,
            (Self::End, true) => Self::Start,
            _ => self,
        }
    }
}

/// Something to position against that isn't an element: a point, like the
/// pointer for a context menu, or anything with a bounding rectangle, like a
/// text selection's range. Read on every check, so it can move.
#[derive(Clone)]
pub enum VirtualAnchor {
    /// Anything with a bounding rectangle, upstream's `{ getBoundingClientRect }`.
    Rect(Rc<dyn Fn() -> Bounds<Pixels>>),
    /// A point, upstream's `{ x, y }`.
    Point(Point<Pixels>),
}

impl std::fmt::Debug for VirtualAnchor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rect(rect) => f.debug_tuple("Rect").field(&rect()).finish(),
            Self::Point(point) => f.debug_tuple("Point").field(point).finish(),
        }
    }
}

/// An element, a point or a rectangle a popup is positioned against.
#[derive(Clone, Debug)]
pub enum Anchor {
    /// A part's element. It has no box while it isn't rendered.
    Element(Rc<PartHandle>),
    /// A point or a rectangle.
    Virtual(VirtualAnchor),
}

impl Anchor {
    /// Like renderedRect, distinguish a hidden host from a visible point.
    pub(crate) fn rendered_rect(&self) -> Option<Bounds<Pixels>> {
        match self {
            Self::Element(handle) if handle.display_none.get() => None,
            _ => self.rect(),
        }
    }

    /// The bounding rectangle, including the empty rectangle of a hidden host.
    pub(crate) fn rect(&self) -> Option<Bounds<Pixels>> {
        match self {
            Self::Element(handle) if handle.is_connected() => handle.bounds(),
            Self::Element(_) => None,
            Self::Virtual(VirtualAnchor::Rect(rect)) => Some(rect()),
            Self::Virtual(VirtualAnchor::Point(origin)) => {
                Some(Bounds::new(*origin, size(px(0.), px(0.))))
            }
        }
    }
}

impl From<Rc<PartHandle>> for Anchor {
    fn from(handle: Rc<PartHandle>) -> Self {
        Self::Element(handle)
    }
}

impl From<VirtualAnchor> for Anchor {
    fn from(anchor: VirtualAnchor) -> Self {
        Self::Virtual(anchor)
    }
}

impl From<Point<Pixels>> for Anchor {
    fn from(point: Point<Pixels>) -> Self {
        Self::Virtual(VirtualAnchor::Point(point))
    }
}

/// Placement options every positioned popup takes. Components document their
/// own defaults: `None` means the component's.
#[derive(Clone, Debug, Default)]
pub struct PositionProps {
    /// Which side of the anchor the popup opens on. Flips to the other side when there isn't room.
    pub side: Option<Side>,
    /// How the popup lines up with the anchor along that side. `Start` and `End` follow the reading direction.
    pub align: Option<Align>,
    /// Gap between the anchor and the popup.
    #[doc(alias = "sideOffset")]
    pub side_offset: Option<Pixels>,
    /// Shift along the anchor.
    #[doc(alias = "alignOffset")]
    pub align_offset: Option<Pixels>,
    /// Space to keep from the viewport edges. Defaults to 8.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Option<Pixels>,
    /// Space to keep between the arrow and the popup's corners. Defaults to 6.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Option<Pixels>,
    /// Positions the popup against this instead of its trigger. It's read on
    /// every check, so it can move.
    pub anchor: Option<Anchor>,
}

impl PositionProps {
    // What `position` reads, from these props and the component's defaults
    // (`placementOptions` in `popups/popup-features.ts`).
    pub(crate) fn options(&self, defaults: PositionOptions) -> PositionOptions {
        PositionOptions {
            side: self.side.unwrap_or(defaults.side),
            align: self.align.unwrap_or(defaults.align),
            side_offset: self.side_offset.unwrap_or(defaults.side_offset),
            align_offset: self.align_offset.unwrap_or(defaults.align_offset),
            collision_padding: self.collision_padding.unwrap_or(defaults.collision_padding),
            arrow_padding: self.arrow_padding.unwrap_or(defaults.arrow_padding),
            ..defaults
        }
    }
}

/// How [`position`] places an element against its anchor.
#[derive(Clone, Debug)]
pub struct PositionOptions {
    /// Which side of the anchor it opens on. Defaults to `Bottom`.
    pub side: Side,
    /// How it lines up with the anchor along that side. Defaults to `Start`.
    pub align: Align,
    /// Gap between the anchor and the element. Defaults to 4.
    #[doc(alias = "sideOffset")]
    pub side_offset: Pixels,
    /// Shift along the anchor. Defaults to 0.
    #[doc(alias = "alignOffset")]
    pub align_offset: Pixels,
    /// Space to keep from the viewport edges. Defaults to 8.
    #[doc(alias = "collisionPadding")]
    pub collision_padding: Pixels,
    /// A part inside that points at the anchor, like an arrow, placed along the
    /// edge facing it. Its size is read on every check, so an arrow that
    /// renders later is still found.
    pub arrow: Option<Rc<PartHandle>>,
    /// Space to keep between the arrow and the corners. Defaults to 6.
    #[doc(alias = "arrowPadding")]
    pub arrow_padding: Pixels,
    /// Whether the layout runs right to left. Upstream reads the element's
    /// computed `direction`, which GPUI doesn't have.
    pub rtl: bool,
}

impl Default for PositionOptions {
    fn default() -> Self {
        Self {
            side: Side::Bottom,
            align: Align::Start,
            side_offset: px(4.),
            align_offset: px(0.),
            collision_padding: px(8.),
            arrow: None,
            arrow_padding: px(6.),
            rtl: false,
        }
    }
}

impl PositionOptions {
    fn placing(&self) -> Placing {
        Placing {
            side: self.side,
            align: self.align,
            side_offset: self.side_offset,
            align_offset: self.align_offset,
            collision_padding: self.collision_padding,
            rtl: self.rtl,
            inside: false,
        }
    }
}

// What `computePlacement` takes: the options without the arrow, and whether
// the popup was inside its anchor last time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placing {
    pub side: Side,
    pub align: Align,
    pub side_offset: Pixels,
    pub align_offset: Pixels,
    pub collision_padding: Pixels,
    pub rtl: bool,
    pub inside: bool,
}

impl From<&PositionOptions> for Placing {
    fn from(options: &PositionOptions) -> Self {
        options.placing()
    }
}

/// Computed window position and sizing space for a popup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Placement {
    /// Popup origin in window coordinates.
    pub origin: Point<Pixels>,
    /// Side chosen after collision resolution.
    pub side: PhysicalSide,
    /// Requested logical alignment.
    pub align: Align,
    /// Space available on the chosen side.
    pub available: Size<Pixels>,
    /// Whether the popup was placed inside the anchor.
    pub inside: bool,
}

#[derive(Clone, Copy)]
struct Span {
    start: Pixels,
    length: Pixels,
}

impl Span {
    fn end(self) -> Pixels {
        self.start + self.length
    }
}

fn spans(bounds: Bounds<Pixels>, vertical: bool) -> (Span, Span) {
    let x = Span {
        start: bounds.origin.x,
        length: bounds.size.width,
    };
    let y = Span {
        start: bounds.origin.y,
        length: bounds.size.height,
    };
    if vertical { (y, x) } else { (x, y) }
}

fn clamp(value: Pixels, min: Pixels, max: Pixels) -> Pixels {
    value.max(min).min(max.max(min))
}

/// Computes popup placement using its measured size and the visible viewport.
/// Coordinates are logical pixels and may include a nonzero viewport origin.
pub(crate) fn compute_placement(
    anchor: Bounds<Pixels>,
    popup: Size<Pixels>,
    viewport: Bounds<Pixels>,
    options: impl Into<Placing>,
) -> Placement {
    let options = options.into();
    let mut side = options.side.physical(options.rtl);
    let vertical = side.vertical();
    let (anchor_main, anchor_cross) = spans(anchor, vertical);
    let (view_main, view_cross) = spans(viewport, vertical);
    let (popup_main, popup_cross) = spans(Bounds::new(point(px(0.), px(0.)), popup), vertical);
    let padding = options.collision_padding;
    let main_min = view_main.start + padding;
    let main_max = view_main.end() - padding;
    let candidate = |side: PhysicalSide| {
        let (origin, room) = if side.before() {
            let edge = anchor_main.start - options.side_offset;
            (edge - popup_main.length, edge - main_min)
        } else {
            let edge = anchor_main.end() + options.side_offset;
            (edge, main_max - edge)
        };
        (origin, room)
    };
    let (mut main, mut room) = candidate(side);
    if room < popup_main.length {
        let other_side = side.opposite();
        let (other_main, other_room) = candidate(other_side);
        if other_room > room {
            side = other_side;
            main = other_main;
            room = other_room;
        }
    }
    let inside = room < popup_main.length
        && popup_main.length > px(0.)
        && (anchor_main.length >= popup_main.length || options.inside);
    if inside {
        main = clamp(
            clamp(main, main_min, main_max - popup_main.length),
            anchor_main.start,
            anchor_main.end() - popup_main.length,
        );
        room = view_main.length - padding * 2.;
    }

    let cross = match options.align.physical(options.rtl && vertical) {
        Align::Start => anchor_cross.start + options.align_offset,
        Align::Center => {
            anchor_cross.start
                + (anchor_cross.length - popup_cross.length) / 2.
                + options.align_offset
        }
        Align::End => anchor_cross.end() - popup_cross.length - options.align_offset,
    };
    let shifted = clamp(
        cross,
        view_cross.start + padding,
        view_cross.end() - padding - popup_cross.length,
    );
    let cross = if shifted == cross {
        cross
    } else {
        clamp(
            shifted,
            anchor_cross.start - popup_cross.length,
            anchor_cross.end(),
        )
    };

    let room = room.max(px(0.));
    let cross_room = (view_cross.length - padding * 2.).max(px(0.));
    let (origin, available) = if vertical {
        (point(cross, main), size(cross_room, room))
    } else {
        (point(main, cross), size(room, cross_room))
    };
    Placement {
        origin,
        side,
        align: options.align,
        available,
        inside,
    }
}

/// A bound trigger without a kernel part still has an element lifetime.
/// Its rendered box is distinct from raw layout used for focus and hit testing.
#[derive(Debug, Default)]
pub(crate) struct TriggerBox {
    pub(crate) bounds: Cell<Option<Bounds<Pixels>>>,
    pub(crate) pending: Cell<bool>,
}

pub(crate) enum PositionAnchor {
    Explicit(Anchor),
    Trigger(Rc<TriggerBox>),
}

impl PositionAnchor {
    pub(crate) fn rendered_rect(&self) -> Option<Bounds<Pixels>> {
        match self {
            Self::Explicit(anchor) => anchor.rendered_rect(),
            Self::Trigger(trigger) => trigger.bounds.get(),
        }
    }

    // Only allocation identity matters here. A weak reference distinguishes
    // a newly bound trigger with the same key without keeping the old one alive.
    fn connected_identity(&self) -> Option<Weak<dyn Any>> {
        match self {
            Self::Explicit(Anchor::Virtual(_)) => None,
            Self::Explicit(Anchor::Element(part)) => part
                .is_connected()
                .then(|| Rc::downgrade(part) as Weak<dyn Any>),
            Self::Trigger(trigger) => Some(Rc::downgrade(trigger) as Weak<dyn Any>),
        }
    }
}

/// Tracks an anchored popup across native layout passes.
#[derive(Debug, Default)]
pub(crate) struct Position {
    surroundings: Option<(Bounds<Pixels>, Bounds<Pixels>, Placing)>,
    placement: Option<Placement>,
    rendered: Option<Weak<dyn Any>>,
    pending_trigger: Weak<TriggerBox>,
}

impl Position {
    /// A missing anchor leaves the last rendered identity alone. Only losing
    /// the box of that same, still connected element proposes dismissal.
    pub(crate) fn sample(
        &mut self,
        anchor: Option<&PositionAnchor>,
        on_hidden: Option<&OnAnchorHidden>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        // A trigger on another deferred surface can prepaint after this
        // panel. Wait one draw for its first measurement as this anchor.
        // On subsequent late draws the last committed box belongs to it.
        let pending = std::mem::take(&mut self.pending_trigger);
        let anchor = anchor?;
        if let PositionAnchor::Trigger(trigger) = anchor
            && trigger.pending.get()
        {
            self.pending_trigger = Rc::downgrade(trigger);
            if !pending.ptr_eq(&self.pending_trigger) {
                window.defer(cx, |window, _| window.refresh());
                return None;
            }
        }
        let (bounds, hidden) = self.observe(anchor);
        if hidden && let Some(hidden) = on_hidden.cloned() {
            window.defer(cx, move |window, cx| hidden(window, cx));
        }
        // Before the first placement an unrendered element still supplies
        // its empty bounding rectangle. Subsequent losses retain placement.
        bounds.or_else(|| self.placement.is_none().then(Bounds::default))
    }

    // A still-open popup can lose its anchor even while an ancestor
    // suppresses its layout. Consume the transition before asking to close.
    pub(crate) fn observe(&mut self, anchor: &PositionAnchor) -> (Option<Bounds<Pixels>>, bool) {
        let bounds = anchor.rendered_rect();
        if bounds.is_some() {
            self.rendered = anchor.connected_identity();
        } else if let (Some(last), Some(current)) = (&self.rendered, anchor.connected_identity())
            && last.ptr_eq(&current)
        {
            self.rendered = None;
            return (None, true);
        }
        (bounds, false)
    }

    pub(crate) fn last_anchor(&self) -> Option<Bounds<Pixels>> {
        self.surroundings.map(|(anchor, _, _)| anchor)
    }

    pub(crate) fn update(
        &mut self,
        anchor: Option<Bounds<Pixels>>,
        popup: Size<Pixels>,
        viewport: Bounds<Pixels>,
        options: impl Into<Placing>,
    ) -> Placement {
        if anchor.is_none()
            && let Some(placement) = self.placement
        {
            return placement;
        }
        let anchor = anchor.unwrap_or_default();
        let mut options = options.into();
        let surroundings = (
            anchor,
            viewport,
            Placing {
                inside: false,
                ..options
            },
        );
        options.inside |= self.surroundings == Some(surroundings)
            && self.placement.is_some_and(|placement| placement.inside);
        let placement = compute_placement(anchor, popup, viewport, options);
        self.placement = Some(placement);
        self.surroundings = Some(surroundings);
        placement
    }
}

fn rounded(value: Pixels) -> Pixels {
    px((f32::from(value) + 0.5).floor())
}

/// Center of the anchor projected onto the popup edge, kept clear of the corners.
pub(crate) fn arrow_offset(
    anchor: Bounds<Pixels>,
    padding_box: Bounds<Pixels>,
    side: PhysicalSide,
    padding: Pixels,
) -> Pixels {
    let (_, anchor) = spans(anchor, side.vertical());
    let (_, edge) = spans(padding_box, side.vertical());
    rounded(clamp(
        anchor.start + anchor.length / 2. - edge.start,
        padding,
        edge.length - padding,
    ))
}

/// Where an arrow sits along the popup's edge facing the anchor. Upstream
/// writes these as the arrow's `left` or `top` and `data-arrow-clamped`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ArrowPlacement {
    /// Distance from the start of the popup's edge to the start of the arrow.
    pub offset: Pixels,
    /// Whether corner clearance kept the arrow from centering on the anchor.
    pub clamped: bool,
}

impl ArrowPlacement {
    pub(crate) fn origin(
        self,
        popup: Bounds<Pixels>,
        size: Size<Pixels>,
        side: PhysicalSide,
    ) -> Point<Pixels> {
        match side {
            PhysicalSide::Top => gpui::point(
                popup.left() + self.offset,
                popup.bottom() - size.height / 2.,
            ),
            PhysicalSide::Bottom => {
                gpui::point(popup.left() + self.offset, popup.top() - size.height / 2.)
            }
            PhysicalSide::Left => {
                gpui::point(popup.right() - size.width / 2., popup.top() + self.offset)
            }
            PhysicalSide::Right => {
                gpui::point(popup.left() - size.width / 2., popup.top() + self.offset)
            }
        }
    }
}

/// Computes the placement of an arrow with a measured layout size.
pub(crate) fn compute_arrow(
    anchor: Bounds<Pixels>,
    popup: Bounds<Pixels>,
    arrow: Size<Pixels>,
    side: PhysicalSide,
    padding: Pixels,
) -> ArrowPlacement {
    let vertical = side.vertical();
    let (_, anchor) = spans(anchor, vertical);
    let (_, edge) = spans(popup, vertical);
    let length = if vertical { arrow.width } else { arrow.height };
    let ideal = anchor.start + (anchor.length - length) / 2. - edge.start;
    let offset = clamp(ideal, padding, edge.length - length - padding);
    ArrowPlacement {
        offset: rounded(offset),
        clamped: f32::from(offset - ideal).abs() > 0.5,
    }
}

/// Popup-local origin for an animation originating at the anchor.
pub(crate) fn transform_origin(
    anchor: Bounds<Pixels>,
    popup: Size<Pixels>,
    placement: Placement,
    rtl: bool,
) -> Point<Pixels> {
    let vertical = placement.side.vertical();
    let (anchor_main, anchor_cross) = spans(anchor, vertical);
    let (popup_main, popup_cross) = spans(Bounds::new(placement.origin, popup), vertical);
    let cross = match placement.align.physical(vertical && rtl) {
        Align::Start => anchor_cross.start,
        Align::Center => anchor_cross.start + anchor_cross.length / 2.,
        Align::End => anchor_cross.end(),
    } - popup_cross.start;
    let main = match (placement.inside, placement.side.before()) {
        (true, true) => popup_main.length,
        (true, false) => px(0.),
        (false, true) => anchor_main.start - popup_main.start,
        (false, false) => anchor_main.end() - popup_main.start,
    };
    if vertical {
        point(cross, main)
    } else {
        point(main, cross)
    }
}

/// Snaps a window position to the physical pixel grid.
pub(crate) fn snap_origin(origin: Point<Pixels>, window: &Window) -> Point<Pixels> {
    let scale = window.scale_factor();
    point(
        rounded(origin.x * scale) / scale,
        rounded(origin.y * scale) / scale,
    )
}

/// What a positioned popup's styles can size and place it by. Upstream writes
/// these on the element as `data-side`, `data-align`, `--anchor-width`,
/// `--anchor-height`, `--available-width`, `--available-height`,
/// `--transform-origin` and `--arrow-offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PopupGeometry {
    /// The anchor's size, such as `--anchor-width`.
    pub anchor: Size<Pixels>,
    /// The room on the popup's side, such as `--available-height`.
    pub available: Size<Pixels>,
    /// The side the popup is on, `data-side`.
    pub side: PhysicalSide,
    /// How it lines up with the anchor, `data-align`.
    pub align: Align,
    /// The point the popup grows from, relative to its own origin, `--transform-origin`.
    pub transform_origin: Point<Pixels>,
    /// How far along the edge facing the anchor its center falls, `--arrow-offset`.
    pub arrow_offset: Pixels,
    /// Where the options' arrow goes, once it has a size.
    pub arrow: Option<ArrowPlacement>,
}

impl Default for PopupGeometry {
    fn default() -> Self {
        Self {
            anchor: Size::default(),
            available: Size::default(),
            side: PhysicalSide::Bottom,
            align: Align::Start,
            transform_origin: Point::default(),
            arrow_offset: px(0.),
            arrow: None,
        }
    }
}

impl PopupGeometry {
    /// The geometry of a popup of `popup` size placed against `anchor`.
    pub(crate) fn of(
        anchor: Bounds<Pixels>,
        popup: Size<Pixels>,
        placement: Placement,
        options: &PositionOptions,
    ) -> Self {
        let bounds = Bounds::new(placement.origin, popup);
        let arrow = options
            .arrow
            .as_ref()
            .and_then(|arrow| arrow.bounds())
            .map(|arrow| {
                compute_arrow(
                    anchor,
                    bounds,
                    arrow.size,
                    placement.side,
                    options.arrow_padding,
                )
            });
        Self {
            anchor: anchor.size,
            available: placement.available,
            side: placement.side,
            align: placement.align,
            transform_origin: transform_origin(anchor, popup, placement, options.rtl),
            arrow_offset: arrow_offset(anchor, bounds, placement.side, options.arrow_padding),
            arrow,
        }
    }
}

/// Runs once each time an anchor element stops rendering.
pub type OnAnchorHidden = Rc<dyn Fn(&mut Window, &mut App)>;

type Build = Rc<dyn Fn(PopupGeometry, Bounds<Pixels>, &mut Window, &mut App) -> AnyElement>;

/// Places a popup beside its anchor and keeps it there while anything moves,
/// flipping to the other side when there isn't room. The anchor can be a part,
/// a point for a context menu at the pointer, or a rectangle read on every
/// frame. `el` builds the popup from its [`PopupGeometry`], which upstream
/// writes as attributes and CSS variables. `on_anchor_hidden` runs once each
/// time an anchor part stops rendering; the popup stays where it was.
///
/// The popup draws above everything else, like upstream's top layer, for as
/// long as the returned element renders: leaving it out is the cleanup.
///
/// ```
/// # use gpui::{point, px, div, IntoElement, ParentElement};
/// # use gpui_ui_sdk::platform::*;
/// let menu = position(
///     point(px(120.), px(80.)),
///     |_geometry, _window, _cx| div().child("Copy").into_any_element(),
///     PositionOptions { side_offset: px(2.), ..PositionOptions::default() },
///     None,
/// );
/// ```
#[track_caller]
pub fn position(
    anchor: impl Into<Anchor>,
    el: impl Fn(PopupGeometry, &mut Window, &mut App) -> AnyElement + 'static,
    options: PositionOptions,
    on_anchor_hidden: Option<OnAnchorHidden>,
) -> impl IntoElement {
    position_with_anchor(
        anchor.into(),
        None,
        move |geometry, _, w, cx| el(geometry, w, cx),
        options,
        on_anchor_hidden,
    )
}

// Share the exact anchor sample with parts that are measured during prepaint.
// A virtual anchor can move between calls, even within a single frame.
#[track_caller]
pub(crate) fn position_with_anchor(
    anchor: Anchor,
    controls: Option<(crate::platform::ControlTarget, &'static str, &'static str)>,
    el: impl Fn(PopupGeometry, Bounds<Pixels>, &mut Window, &mut App) -> AnyElement + 'static,
    options: PositionOptions,
    on_anchor_hidden: Option<OnAnchorHidden>,
) -> impl IntoElement {
    deferred(Positioned {
        controls,
        id: ElementId::CodeLocation(*Location::caller()),
        anchor: PositionAnchor::Explicit(anchor),
        build: Rc::new(el),
        options,
        on_anchor_hidden,
        child: None,
    })
}

struct Positioned {
    controls: Option<(crate::platform::ControlTarget, &'static str, &'static str)>,
    id: ElementId,
    anchor: PositionAnchor,
    build: Build,
    options: PositionOptions,
    on_anchor_hidden: Option<OnAnchorHidden>,
    child: Option<AnyElement>,
}

#[derive(Default)]
struct Placed {
    position: Position,
    measured: Size<Pixels>,
    // Where the popup was last drawn, for when its anchor stops rendering.
    last: Option<(Point<Pixels>, PopupGeometry, Bounds<Pixels>)>,
}

impl Positioned {
    fn laid_out(
        &self,
        geometry: PopupGeometry,
        anchor: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> (AnyElement, Size<Pixels>) {
        let mut child = (self.build)(geometry, anchor, window, cx);
        let space = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
        let size = child.layout_as_root(space, window, cx);
        (child, size)
    }
}

impl Element for Positioned {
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
        // The layer is only built during prepaint, after its trigger has
        // already emitted its accessibility metadata.
        if let Some((target, layer, panel)) = &self.controls {
            target.register_path(Some((*layer).into()), (*panel).into(), window, cx);
        }
        let style = Style {
            position: gpui::Position::Absolute,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(id) = id else { return };
        let view = Bounds::new(Point::default(), window.viewport_size());
        let child = window.with_element_state::<Placed, _>(id, |placed, window| {
            let mut placed = placed.unwrap_or_default();
            let Some(anchor) = placed.position.sample(
                Some(&self.anchor),
                self.on_anchor_hidden.as_ref(),
                window,
                cx,
            ) else {
                let child = placed.last.map(|(origin, geometry, anchor)| {
                    let (mut child, _) = self.laid_out(geometry, anchor, window, cx);
                    child.prepaint_at(origin, window, cx);
                    child
                });
                return (child, placed);
            };
            // The side depends on the popup's size, and its size on the room
            // its side has: the last size decides, or else the whole window.
            let guess = if placed.measured.height > px(0.) {
                placed.measured
            } else {
                size(placed.measured.width, view.size.height)
            };
            let guessed = compute_placement(anchor, guess, view, &self.options);
            let geometry = PopupGeometry::of(anchor, guess, guessed, &self.options);
            let (mut child, mut popup) = self.laid_out(geometry, anchor, window, cx);
            let mut placement = placed
                .position
                .update(Some(anchor), popup, view, &self.options);
            if placement.side != guessed.side {
                let geometry = PopupGeometry::of(anchor, popup, placement, &self.options);
                (child, popup) = self.laid_out(geometry, anchor, window, cx);
                placement = placed
                    .position
                    .update(Some(anchor), popup, view, &self.options);
            }
            let geometry = PopupGeometry::of(anchor, popup, placement, &self.options);
            let origin = snap_origin(placement.origin, window);
            child.prepaint_at(origin, window, cx);
            placed.measured = popup;
            placed.last = Some((origin, geometry, anchor));
            (Some(child), placed)
        });
        self.child = child;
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
        if let Some(child) = self.child.as_mut() {
            child.paint(window, cx);
        }
    }
}

#[cfg(all(test, any(not(sdk_focus), sdk_focus = "platform")))]
mod tests;
