//! Popup placement and viewport measurements in GPUI window coordinates.

use gpui::{
    App, Bounds, Context, Edges, Pixels, Point, Size, Subscription, Window, point, px, size,
};

/// Preferred popup side, including reading-direction-relative sides.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    /// Above the anchor.
    Top,
    /// Below the anchor.
    #[default]
    Bottom,
    /// Left of the anchor.
    Left,
    /// Right of the anchor.
    Right,
    /// At the inline start.
    Start,
    /// At the inline end.
    End,
    /// Alias for inline start.
    InlineStart,
    /// Alias for inline end.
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
    pub fn physical(self, rtl: bool) -> PhysicalSide {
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

/// Alignment along the edge of an anchor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// Align at the start.
    #[default]
    Start,
    /// Align at the center.
    Center,
    /// Align at the end.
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

/// Popup geometry options, in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionOptions {
    /// Preferred side before collision resolution.
    pub side: Side,
    /// Alignment along the anchor edge.
    pub align: Align,
    /// Distance between anchor and popup.
    pub side_offset: Pixels,
    /// Inset from the aligned edge or shift from center.
    pub align_offset: Pixels,
    /// Clearance from viewport edges.
    pub collision_padding: Pixels,
    /// Clearance from popup corners for the arrow.
    pub arrow_padding: Pixels,
    /// Whether to resolve inline geometry right to left.
    pub rtl: bool,
    /// Whether the previous placement for this geometry was inside the anchor.
    pub inside: bool,
}

impl Default for PositionOptions {
    fn default() -> Self {
        Self {
            side: Side::Bottom,
            align: Align::Start,
            side_offset: px(4.),
            align_offset: px(0.),
            collision_padding: px(8.),
            arrow_padding: px(6.),
            rtl: false,
            inside: false,
        }
    }
}

/// Computed window position and sizing space for a popup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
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

/// Anchor at a point, such as a context-menu click.
#[must_use]
pub fn point_anchor(origin: Point<Pixels>) -> Bounds<Pixels> {
    Bounds::new(origin, size(px(0.), px(0.)))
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
#[must_use]
pub fn compute_placement(
    anchor: Bounds<Pixels>,
    popup: Size<Pixels>,
    viewport: Bounds<Pixels>,
    options: PositionOptions,
) -> Placement {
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

/// Tracks an anchored popup across native layout passes.
#[derive(Debug, Default)]
pub struct Position {
    surroundings: Option<(Bounds<Pixels>, Bounds<Pixels>, PositionOptions)>,
    placement: Option<Placement>,
    anchor_visible: bool,
}

/// Result of a popup placement update.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionUpdate {
    /// Last placement, retained when the anchor stops rendering.
    pub placement: Option<Placement>,
    /// Whether a previously visible anchor became hidden on this pass.
    pub anchor_hidden: bool,
}

impl Position {
    /// Updates from the current prepaint bounds and measured popup size.
    /// Pass no anchor when its layout box is absent.
    pub fn update(
        &mut self,
        anchor: Option<Bounds<Pixels>>,
        popup: Size<Pixels>,
        viewport: Bounds<Pixels>,
        mut options: PositionOptions,
    ) -> PositionUpdate {
        let anchor_hidden = self.anchor_visible && anchor.is_none();
        self.anchor_visible = anchor.is_some();
        if let Some(anchor) = anchor {
            let surroundings = (
                anchor,
                viewport,
                PositionOptions {
                    arrow_padding: px(0.),
                    inside: false,
                    ..options
                },
            );
            options.inside |= self.surroundings == Some(surroundings)
                && self.placement.is_some_and(|placement| placement.inside);
            self.placement = Some(compute_placement(anchor, popup, viewport, options));
            self.surroundings = Some(surroundings);
        } else {
            self.surroundings = None;
        }
        PositionUpdate {
            placement: self.placement,
            anchor_hidden,
        }
    }
}

fn rounded(value: Pixels) -> Pixels {
    px((f32::from(value) + 0.5).floor())
}

/// Center of the anchor projected onto the popup edge, kept clear of the corners.
#[must_use]
pub fn arrow_offset(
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

/// Placement of a measured arrow along the popup edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArrowPlacement {
    /// Distance from the start of the popup edge to the start of the arrow.
    pub offset: Pixels,
    /// Whether corner clearance prevented the arrow from centering.
    pub clamped: bool,
}

/// Computes the placement of an arrow with a measured layout size.
#[must_use]
pub fn compute_arrow(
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
#[must_use]
pub fn transform_origin(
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
#[must_use]
pub fn snap_origin(origin: Point<Pixels>, window: &Window) -> Point<Pixels> {
    let scale = window.scale_factor();
    point(
        rounded(origin.x * scale) / scale,
        rounded(origin.y * scale) / scale,
    )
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

    #[test]
    fn selects_side_shifts_and_reports_available_space() {
        let viewport = rect(0., 0., 1000., 800.);
        let popup = size(px(200.), px(300.));
        let options = PositionOptions::default();
        let place = |anchor| compute_placement(anchor, popup, viewport, options);
        let normal = place(rect(100., 100., 80., 30.));
        assert_eq!(normal.side, PhysicalSide::Bottom);
        assert_eq!(normal.origin, point(px(100.), px(134.)));
        assert_eq!(normal.available, size(px(984.), px(658.)));
        let flipped = place(rect(100., 700., 80., 30.));
        assert_eq!(flipped.side, PhysicalSide::Top);
        assert_eq!(flipped.origin.y, px(396.));
        assert_eq!(place(rect(950., 100., 40., 30.)).origin.x, px(792.));
        assert_eq!(place(rect(-600., 100., 80., 30.)).origin.x, px(-520.));
        assert_eq!(place(rect(0., -2000., 1000., 800.)).origin.y, px(-1196.));
        let inside = place(viewport);
        assert!(inside.inside);
        assert_eq!(inside.side, PhysicalSide::Bottom);
        assert_eq!(inside.origin, point(px(8.), px(492.)));
        assert_eq!(inside.available.height, px(784.));
        let tall = compute_placement(
            rect(100., 300., 80., 30.),
            size(px(200.), px(700.)),
            viewport,
            options,
        );
        assert_eq!(tall.side, PhysicalSide::Bottom);
    }

    #[test]
    fn aligns_logically_and_flips_submenus() {
        let viewport = rect(0., 0., 1000., 800.);
        let popup = size(px(200.), px(300.));
        let anchor = rect(500., 100., 80., 30.);
        let place = |side, rtl| {
            compute_placement(
                anchor,
                popup,
                viewport,
                PositionOptions {
                    side,
                    rtl,
                    ..Default::default()
                },
            )
        };
        assert_eq!(place(Side::Bottom, true).origin.x, px(380.));
        for rtl in [false, true] {
            assert_eq!(place(Side::Start, rtl), place(Side::InlineStart, rtl));
            assert_eq!(place(Side::End, rtl), place(Side::InlineEnd, rtl));
        }
        assert_eq!(place(Side::InlineStart, false).side, PhysicalSide::Left);
        assert_eq!(place(Side::InlineStart, true).side, PhysicalSide::Right);
        let submenu = compute_placement(
            rect(850., 100., 120., 30.),
            popup,
            viewport,
            PositionOptions {
                side: Side::Right,
                side_offset: px(0.),
                ..Default::default()
            },
        );
        assert_eq!(submenu.side, PhysicalSide::Left);
        assert_eq!(submenu.origin.x, px(650.));
    }

    #[test]
    fn uses_panned_viewport_and_preserves_explicit_offset_when_it_fits() {
        let popup = size(px(200.), px(300.));
        let viewport = rect(640., 200., 640., 400.);
        let options = PositionOptions::default();
        let below = compute_placement(rect(1100., 300., 80., 30.), popup, viewport, options);
        assert_eq!(below.side, PhysicalSide::Bottom);
        assert_eq!(below.origin.x, px(1072.));
        assert_eq!(below.available.height, px(258.));
        let above = compute_placement(rect(1100., 500., 80., 30.), popup, viewport, options);
        assert_eq!(above.side, PhysicalSide::Top);
        assert_eq!(above.origin.y, px(196.));
        let offset = compute_placement(
            rect(100., 100., 80., 30.),
            popup,
            rect(0., 0., 1000., 800.),
            PositionOptions {
                align_offset: px(200.),
                ..options
            },
        );
        assert_eq!(offset.origin.x, px(300.));
    }

    #[test]
    fn centers_arrows_and_clamps_at_corners() {
        let popup = rect(100., 200., 200., 80.);
        let pad = px(6.);
        let above = rect(150., 150., 40., 20.);
        assert_eq!(
            arrow_offset(above, popup, PhysicalSide::Bottom, pad),
            px(70.)
        );
        assert_eq!(
            arrow_offset(rect(20., 220., 40., 20.), popup, PhysicalSide::Right, pad),
            px(30.)
        );
        let far_left = rect(0., 150., 20., 20.);
        assert_eq!(
            arrow_offset(far_left, popup, PhysicalSide::Bottom, pad),
            px(6.)
        );
        assert_eq!(
            arrow_offset(rect(400., 150., 20., 20.), popup, PhysicalSide::Top, pad),
            px(194.)
        );
        assert_eq!(
            compute_arrow(
                above,
                popup,
                size(px(12.), px(8.)),
                PhysicalSide::Bottom,
                pad
            ),
            ArrowPlacement {
                offset: px(64.),
                clamped: false
            }
        );
        assert!(
            compute_arrow(
                far_left,
                popup,
                size(px(12.), px(8.)),
                PhysicalSide::Bottom,
                pad
            )
            .clamped
        );
    }

    #[test]
    fn follows_moving_anchors_and_retains_last_position_when_hidden() {
        let viewport = rect(0., 0., 1000., 800.);
        let popup = size(px(200.), px(300.));
        let options = PositionOptions::default();
        let mut position = Position::default();
        let first = position.update(Some(rect(100., 100., 80., 30.)), popup, viewport, options);
        let moved = position.update(Some(rect(100., 700., 80., 30.)), popup, viewport, options);
        assert_ne!(moved.placement, first.placement);
        let hidden = position.update(None, popup, viewport, options);
        assert!(hidden.anchor_hidden);
        assert_eq!(hidden.placement, moved.placement);
        assert!(
            !position
                .update(None, popup, viewport, options)
                .anchor_hidden
        );
    }

    #[test]
    fn stays_inside_when_only_popup_size_changes() {
        let viewport = rect(0., 0., 1000., 800.);
        let anchor = Some(rect(0., 250., 1000., 300.));
        let mut position = Position::default();
        let options = PositionOptions::default();
        let first = position.update(anchor, size(px(200.), px(300.)), viewport, options);
        let grown = position.update(anchor, size(px(200.), px(310.)), viewport, options);
        assert!(first.placement.unwrap().inside);
        assert!(grown.placement.unwrap().inside);
    }

    #[test]
    fn inside_placement_ignores_arrow_padding_changes() {
        let viewport = rect(0., 0., 1000., 800.);
        let anchor = Some(rect(0., 250., 1000., 300.));
        let mut position = Position::default();
        let options = PositionOptions::default();
        position.update(anchor, size(px(200.), px(300.)), viewport, options);
        let grown = position.update(
            anchor,
            size(px(200.), px(310.)),
            viewport,
            PositionOptions {
                arrow_padding: px(20.),
                ..options
            },
        );
        assert!(grown.placement.unwrap().inside);
    }

    #[test]
    fn native_anchor_offsets_align_flip_and_clamp() {
        let viewport = rect(0., 0., 1000., 800.);
        let popup = size(px(200.), px(120.));
        let options = PositionOptions::default();
        let anchor = rect(950., 100., 40., 30.);
        let below = compute_placement(anchor, popup, viewport, options);
        assert_eq!(below.origin, point(px(792.), px(134.)));
        assert_eq!(below.side, PhysicalSide::Bottom);
        let above = compute_placement(rect(950., 700., 40., 30.), popup, viewport, options);
        assert_eq!(above.origin, point(px(792.), px(576.)));
        assert_eq!(above.side, PhysicalSide::Top);

        let anchor = rect(500., 300., 80., 30.);
        let top = PositionOptions {
            side: Side::Top,
            ..options
        };
        let end = PositionOptions {
            align: Align::End,
            align_offset: px(2.),
            ..top
        };
        let center = PositionOptions {
            align: Align::Center,
            ..top
        };
        assert_eq!(
            compute_placement(anchor, popup, viewport, end).origin.x,
            px(378.)
        );
        assert_eq!(
            compute_placement(anchor, popup, viewport, center).origin.x,
            px(440.)
        );

        let left = PositionOptions {
            side: Side::Left,
            ..options
        };
        let beside = compute_placement(rect(500., 740., 80., 30.), popup, viewport, left);
        assert_eq!(beside.origin, point(px(296.), px(672.)));
        assert_eq!(beside.side, PhysicalSide::Left);
        let flipped = compute_placement(rect(100., 740., 80., 30.), popup, viewport, left);
        assert_eq!(flipped.origin, point(px(184.), px(672.)));
        assert_eq!(flipped.side, PhysicalSide::Right);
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
    fn native_scroll_keeps_placement_attached_to_offscreen_anchor(cx: &mut gpui::TestAppContext) {
        use gpui::{
            InteractiveElement, IntoElement, ParentElement, Render, ScrollHandle,
            StatefulInteractiveElement, Styled, div,
        };
        use std::{cell::RefCell, rc::Rc};

        struct View {
            scroll: ScrollHandle,
            placement: Rc<RefCell<Position>>,
        }

        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let position = self.placement.clone();
                div()
                    .id("scroll")
                    .size_full()
                    .overflow_x_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        div()
                            .w(px(1800.))
                            .h(px(200.))
                            .pt(px(100.))
                            .flex_none()
                            .child(div().w(px(80.)).h(px(30.)))
                            .on_children_prepainted(move |children, _, _| {
                                position.borrow_mut().update(
                                    children.first().copied(),
                                    size(px(200.), px(300.)),
                                    rect(0., 0., 1000., 800.),
                                    PositionOptions::default(),
                                );
                            }),
                    )
            }
        }

        let placement = Rc::new(RefCell::new(Position::default()));
        let (view, cx) = cx.add_window_view(|_, _| View {
            scroll: ScrollHandle::new(),
            placement: placement.clone(),
        });
        cx.simulate_resize(size(px(1000.), px(800.)));
        cx.update(|window, app| window.draw(app).clear(app));
        assert_eq!(placement.borrow().placement.unwrap().origin.x, px(8.));
        view.update(cx, |view, cx| {
            view.scroll.set_offset(point(px(-600.), px(0.)));
            cx.notify();
        });
        cx.update(|window, app| window.draw(app).clear(app));
        assert_eq!(
            placement.borrow().placement.unwrap().origin,
            point(px(-520.), px(134.))
        );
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
